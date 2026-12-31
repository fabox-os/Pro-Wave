// What Guitarix's Faust units expect to find, outside its own build.
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <math.h>
#ifdef _WIN32
#include <malloc.h>
#else
#include <alloca.h>
#endif
#define GUITARIX_AS_PLUGIN
#define _(s) (s)
#include "gx_compiler.h"
#include "gx_plugin.h"
#include "gx_faust_support.h"
