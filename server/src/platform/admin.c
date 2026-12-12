/* Standalone desktop: system administration belongs to the host distribution.
 * Keep the SDK's unavailable-helper contract; never fork a root helper or
 * restore LordOS networking when running alongside NetworkManager. */
#include "../admin.h"

/* Only variadic legacy callbacks remain in C. Rust owns the standalone
 * helper contract and the other compatibility stubs. */
void admin_say(const char *kind, const char *fmt, ...) { (void)kind; (void)fmt; }
void admin_event(const char *fmt, ...) { (void)fmt; }
