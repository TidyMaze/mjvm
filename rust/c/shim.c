// Variadic entry points cannot be written in stable Rust.
#include "jvm.h"
#include <stdarg.h>
void throw_msg(const char *cls, const char *msg);
void throwc(const char *cls, const char *fmt, ...) {
  char b[2048];
  if (fmt) { va_list ap; va_start(ap, fmt); vsnprintf(b, sizeof b, fmt, ap); va_end(ap); }
  throw_msg(cls, fmt ? b : 0);
}
