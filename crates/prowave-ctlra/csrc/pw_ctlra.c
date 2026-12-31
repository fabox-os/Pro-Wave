/* The bridge from Ctlra to Rust: Ctlra's callbacks fill a queue that Rust reads. Everything
   runs on the one thread that polls. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "ctlra.h"

int pw_usb_load(const char *path);

struct pw_event {
	uint32_t kind; /* 0 button, 1 encoder, 2 slider, 3 pad */
	uint32_t id;
	float value;
	char device[64];
	char name[48];
};

#define QUEUE 512

struct pw_hub {
	struct ctlra_t *ctlra;
	struct pw_event queue[QUEUE];
	unsigned head, count;
};

struct pw_dev {
	struct pw_hub *hub;
	struct ctlra_dev_info_t info;
};

static void push(struct pw_dev *d, uint32_t kind, uint32_t id, float value,
		 enum ctlra_event_type_t type)
{
	struct pw_hub *h = d->hub;
	if (h->count == QUEUE)
		return;
	struct pw_event *e = &h->queue[(h->head + h->count++) % QUEUE];
	const char *name = d->info.get_name ? d->info.get_name(type, id) : NULL;
	e->kind = kind;
	e->id = id;
	e->value = value;
	snprintf(e->device, sizeof(e->device), "%s", d->info.device);
	snprintf(e->name, sizeof(e->name), "%s", name ? name : "");
}

static void on_events(struct ctlra_dev_t *dev, uint32_t n, struct ctlra_event_t **events,
		      void *user)
{
	struct pw_dev *d = user;
	(void)dev;
	for (uint32_t i = 0; i < n; i++) {
		const struct ctlra_event_t *e = events[i];
		switch (e->type) {
		case CTLRA_EVENT_BUTTON:
			push(d, 0, e->button.id, e->button.pressed ? 1.f : 0.f,
			     CTLRA_EVENT_BUTTON);
			break;
		case CTLRA_EVENT_ENCODER:
			push(d, 1, e->encoder.id,
			     (e->encoder.flags & CTLRA_EVENT_ENCODER_FLAG_FLOAT)
				     ? e->encoder.delta_float
				     : (float)e->encoder.delta,
			     CTLRA_EVENT_ENCODER);
			break;
		case CTLRA_EVENT_SLIDER:
			push(d, 2, e->slider.id, e->slider.value, CTLRA_EVENT_SLIDER);
			break;
		case CTLRA_EVENT_GRID:
			/* Pressure changes of a held pad carry no new press. */
			if (e->grid.flags & CTLRA_EVENT_GRID_FLAG_BUTTON) {
				float v = 0.f;
				if (e->grid.pressed)
					v = (e->grid.flags & CTLRA_EVENT_GRID_FLAG_PRESSURE)
						    ? e->grid.pressure
						    : 1.f;
				push(d, 3, e->grid.pos, v, CTLRA_EVENT_GRID);
			}
			break;
		default:
			break;
		}
	}
}

static void on_remove(struct ctlra_dev_t *dev, int unexpected, void *user)
{
	(void)dev;
	(void)unexpected;
	free(user);
}

static int on_accept(struct ctlra_t *ctlra, const struct ctlra_dev_info_t *info,
		     struct ctlra_dev_t *dev, void *user)
{
	(void)ctlra;
	struct pw_dev *d = calloc(1, sizeof(*d));
	if (!d)
		return 0;
	d->hub = user;
	d->info = *info;
	ctlra_dev_set_event_func(dev, on_events);
	ctlra_dev_set_callback_userdata(dev, d);
	ctlra_dev_set_remove_func(dev, on_remove);
	return 1;
}

/* NULL when libusb cannot be loaded or started. */
struct pw_hub *pw_hub_new(const char *libusb, int *found)
{
	if (!pw_usb_load(libusb))
		return NULL;
	struct pw_hub *h = calloc(1, sizeof(*h));
	if (!h)
		return NULL;
	h->ctlra = ctlra_create(NULL);
	if (!h->ctlra) {
		free(h);
		return NULL;
	}
	*found = ctlra_probe(h->ctlra, on_accept, h);
	return h;
}

int pw_hub_next(struct pw_hub *h, struct pw_event *out)
{
	if (!h->count)
		ctlra_idle_iter(h->ctlra);
	if (!h->count)
		return 0;
	*out = h->queue[h->head];
	h->head = (h->head + 1) % QUEUE;
	h->count--;
	return 1;
}

void pw_hub_free(struct pw_hub *h)
{
	ctlra_exit(h->ctlra);
	free(h);
}
