#ifndef AXIA_DISPLAY_IDENTITY_H
#define AXIA_DISPLAY_IDENTITY_H
#include "../kms.h"
/* Select the stable identity, appending the connector when an earlier connected output matches. */
int axia_display_unique_identity(const KmsOutput *outputs, int index, char *id, size_t id_cap,
    char *name, size_t name_cap, const char *(*connector_name)(uint32_t));
#endif
