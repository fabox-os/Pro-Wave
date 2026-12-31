/* libusb, loaded when it is first needed, so that neither building nor starting Pro Wave
   needs it. Without it every call fails and no controller is found. */
#include <dlfcn.h>
#include <stdarg.h>
#include <stdlib.h>
#include <libusb.h>

static void *lib;

int pw_usb_load(const char *path)
{
	if (!lib)
		lib = dlopen(path ? path : "libusb-1.0.so.0", RTLD_NOW | RTLD_LOCAL);
	return lib != NULL;
}

/* `real` is the library's own name for the function (not renamed by pw_usb_names.h). */
#define FIND(type, real) \
	static __typeof__(type) fn; \
	if (!fn && lib) \
		fn = (__typeof__(fn))dlsym(lib, real)

#define FORWARD(ret, name, params, args, fail) \
	ret LIBUSB_CALL pwu_##name params \
	{ \
		static ret (LIBUSB_CALL *fn) params; \
		if (!fn && lib) \
			fn = (ret (LIBUSB_CALL *) params)dlsym(lib, "libusb_" #name); \
		return fn ? fn args : fail; \
	}

#define FORWARD_VOID(name, params, args) \
	void LIBUSB_CALL pwu_##name params \
	{ \
		static void (LIBUSB_CALL *fn) params; \
		if (!fn && lib) \
			fn = (void (LIBUSB_CALL *) params)dlsym(lib, "libusb_" #name); \
		if (fn) \
			fn args; \
	}

FORWARD(struct libusb_transfer *, alloc_transfer, (int n), (n), NULL)
FORWARD(int, bulk_transfer, (libusb_device_handle *h, unsigned char ep, unsigned char *d, int l, int *a, unsigned int t), (h, ep, d, l, a, t), LIBUSB_ERROR_OTHER)
FORWARD(int, cancel_transfer, (struct libusb_transfer *x), (x), LIBUSB_ERROR_OTHER)
FORWARD(int, claim_interface, (libusb_device_handle *h, int i), (h, i), LIBUSB_ERROR_OTHER)
FORWARD_VOID(close, (libusb_device_handle *h), (h))
FORWARD(const char *, error_name, (int e), (e), "no libusb")
FORWARD_VOID(exit, (libusb_context *c), (c))
FORWARD_VOID(free_device_list, (libusb_device **l, int u), (l, u))
FORWARD_VOID(free_transfer, (struct libusb_transfer *x), (x))
FORWARD(uint8_t, get_bus_number, (libusb_device *d), (d), 0)
FORWARD(uint8_t, get_device_address, (libusb_device *d), (d), 0)
FORWARD(int, get_device_descriptor, (libusb_device *d, struct libusb_device_descriptor *o), (d, o), LIBUSB_ERROR_OTHER)
FORWARD(ssize_t, get_device_list, (libusb_context *c, libusb_device ***l), (c, l), LIBUSB_ERROR_OTHER)
FORWARD(int, get_port_numbers, (libusb_device *d, uint8_t *p, int n), (d, p, n), 0)
FORWARD(int, get_string_descriptor_ascii, (libusb_device_handle *h, uint8_t i, unsigned char *d, int n), (h, i, d, n), LIBUSB_ERROR_OTHER)
FORWARD(int, handle_events_timeout, (libusb_context *c, struct timeval *t), (c, t), LIBUSB_ERROR_OTHER)
FORWARD(int, handle_events_timeout_completed, (libusb_context *c, struct timeval *t, int *d), (c, t, d), LIBUSB_ERROR_OTHER)
FORWARD(int, has_capability, (uint32_t cap), (cap), 0)
FORWARD(int, init, (libusb_context **c), (c), LIBUSB_ERROR_OTHER)
FORWARD(int, interrupt_transfer, (libusb_device_handle *h, unsigned char ep, unsigned char *d, int l, int *a, unsigned int t), (h, ep, d, l, a, t), LIBUSB_ERROR_OTHER)
FORWARD(int, kernel_driver_active, (libusb_device_handle *h, int i), (h, i), 0)
FORWARD(int, open, (libusb_device *d, libusb_device_handle **h), (d, h), LIBUSB_ERROR_OTHER)
FORWARD(int, release_interface, (libusb_device_handle *h, int i), (h, i), LIBUSB_ERROR_OTHER)
FORWARD(int, set_auto_detach_kernel_driver, (libusb_device_handle *h, int e), (h, e), LIBUSB_ERROR_OTHER)
FORWARD(const char *, strerror, (int e), (e), "no libusb")
FORWARD(int, submit_transfer, (struct libusb_transfer *x), (x), LIBUSB_ERROR_OTHER)
FORWARD(int, hotplug_register_callback,
	(libusb_context *c, int ev, int flags, int vid, int pid, int cls, libusb_hotplug_callback_fn cb, void *u, libusb_hotplug_callback_handle *h),
	(c, ev, flags, vid, pid, cls, cb, u, h), LIBUSB_ERROR_OTHER)
