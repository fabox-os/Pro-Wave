/* A libusb with one Traktor Kontrol F1 plugged in, that answers reads with the reports the
   test leaves in the file named by PW_FAKE_USB (one report of 22 bytes each). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <libusb.h>

static int device, handle;
static struct libusb_transfer *waiting[64];
static int n_waiting;
static long read_at;

int libusb_init(libusb_context **c) { (void)c; return 0; }
void libusb_exit(libusb_context *c) { (void)c; }
ssize_t libusb_get_device_list(libusb_context *c, libusb_device ***out)
{
	static libusb_device *list[2];
	(void)c;
	list[0] = (libusb_device *)&device;
	list[1] = NULL;
	*out = list;
	return 1;
}
void libusb_free_device_list(libusb_device **l, int u) { (void)l; (void)u; }
int libusb_get_device_descriptor(libusb_device *d, struct libusb_device_descriptor *o)
{
	(void)d;
	memset(o, 0, sizeof(*o));
	o->idVendor = 0x17cc;
	o->idProduct = 0x1120;
	return 0;
}
int libusb_open(libusb_device *d, libusb_device_handle **h)
{
	(void)d;
	*h = (libusb_device_handle *)&handle;
	return 0;
}
void libusb_close(libusb_device_handle *h) { (void)h; }
int libusb_claim_interface(libusb_device_handle *h, int i) { (void)h; (void)i; return 0; }
int libusb_release_interface(libusb_device_handle *h, int i) { (void)h; (void)i; return 0; }
int libusb_kernel_driver_active(libusb_device_handle *h, int i) { (void)h; (void)i; return 0; }
int libusb_set_auto_detach_kernel_driver(libusb_device_handle *h, int e) { (void)h; (void)e; return 0; }
int libusb_has_capability(uint32_t c) { (void)c; return 0; }
const char *libusb_strerror(int e) { (void)e; return "fake"; }
const char *libusb_error_name(int e) { (void)e; return "fake"; }
struct libusb_transfer *libusb_alloc_transfer(int n)
{
	(void)n;
	return calloc(1, sizeof(struct libusb_transfer));
}
void libusb_free_transfer(struct libusb_transfer *x) { free(x); }
int libusb_submit_transfer(struct libusb_transfer *x)
{
	if (!(x->endpoint & 0x80)) { /* lights: accepted and dropped */
		x->status = LIBUSB_TRANSFER_COMPLETED;
		x->actual_length = x->length;
	}
	if (n_waiting < 64)
		waiting[n_waiting++] = x;
	return 0;
}
int libusb_cancel_transfer(struct libusb_transfer *x) { (void)x; return 0; }
int libusb_interrupt_transfer(libusb_device_handle *h, unsigned char ep, unsigned char *d, int l, int *a, unsigned int t)
{
	(void)h; (void)ep; (void)d; (void)t;
	if (a)
		*a = l;
	return 0;
}
int libusb_bulk_transfer(libusb_device_handle *h, unsigned char ep, unsigned char *d, int l, int *a, unsigned int t)
{
	return libusb_interrupt_transfer(h, ep, d, l, a, t);
}
static int turn(void)
{
	for (int i = 0; i < n_waiting; i++) {
		struct libusb_transfer *x = waiting[i];
		if (x->endpoint & 0x80) {
			const char *path = getenv("PW_FAKE_USB");
			FILE *f = path ? fopen(path, "rb") : NULL;
			unsigned char report[22];
			if (!f)
				continue;
			int got = !fseek(f, read_at, SEEK_SET) && fread(report, 1, 22, f) == 22;
			fclose(f);
			if (!got)
				continue;
			read_at += 22;
			memcpy(x->buffer, report, 22);
			x->actual_length = 22;
			x->status = LIBUSB_TRANSFER_COMPLETED;
		}
		waiting[i] = waiting[--n_waiting];
		x->callback(x);
		return 1;
	}
	return 0;
}
int libusb_handle_events_timeout_completed(libusb_context *c, struct timeval *t, int *d)
{
	(void)c; (void)t; (void)d;
	for (int i = 0; i < 16; i++)
		if (!turn())
			break;
	return 0;
}
int libusb_handle_events_timeout(libusb_context *c, struct timeval *t)
{
	return libusb_handle_events_timeout_completed(c, t, NULL);
}
