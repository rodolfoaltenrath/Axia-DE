/* Saved display settings, shared with the Rust configuration codec. */
#ifndef AXIA_DISPLAY_CONFIG_H
#define AXIA_DISPLAY_CONFIG_H

#include <stddef.h>

#define MAX_SAVED 16
#define ID_MAX 96
#define DISPLAY_CONFIG_MAX_OUTPUTS 4
#define DISPLAY_CONFIG_MAX_CONNECTORS 8

typedef struct { char id[ID_MAX]; int w, h, refresh, rot, scale, x, y, placed; } Cfg;
typedef struct { Cfg c[MAX_SAVED]; int n, mirror; char main_id[ID_MAX]; } Conf;
typedef struct { int dirty, retry, save_pending; } DisplaySync;
typedef struct { char id[ID_MAX]; int w, h, refresh, rot, scale; } DisplayConfigSnapshot;
typedef struct { char id[ID_MAX]; int x, y; } DisplayPlacementSnapshot;
typedef struct { char id[ID_MAX]; int available; } DisplayOutputIdentity;

/* Application, rollback and deferred-save state. */
void axia_display_sync_mark(DisplaySync *sync);
int axia_display_sync_dirty(const DisplaySync *sync);
int axia_display_sync_take(DisplaySync *sync);
int axia_display_sync_finish(DisplaySync *sync, int ok, Conf *live, const Conf *undo);
int axia_display_sync_request_save(DisplaySync *sync);
int axia_display_sync_take_save(DisplaySync *sync);
/* Returns the selected output count or -1 for invalid input. */
int axia_display_config_select_outputs(const Conf *conf, const DisplayOutputIdentity *outputs, int n, int *indexes);
/* Find or create an entry; at capacity the oldest entry is evicted. */
Cfg *axia_display_config_entry(Conf *conf, const char *id, int create);
/* Stage changes while preserving the previous configuration for undo. */
int axia_display_config_set_mode(Conf *live, Conf *undo, const char *id, int w, int h, int refresh, int rotation, int scale);
int axia_display_config_set_mirror(Conf *live, Conf *undo, int on);
int axia_display_config_set_main(Conf *live, Conf *undo, const char *id, const DisplayPlacementSnapshot *outputs, int n, int old_main, int new_main);
int axia_display_config_set_positions(Conf *live, Conf *undo, const DisplayPlacementSnapshot *outputs, int n, int main);
/* Save current output snapshots into the saved and live configurations. */
int axia_display_config_keep(Conf *saved, Conf *live, const DisplayConfigSnapshot *outputs, int n, int main);
/* Decode only publishes outputs after a complete successful parse. */
int axia_display_config_parse(const char *text, size_t len, Conf *out, int *capture_all);
/* Returns a malloc-owned JSON string, or NULL for invalid input/allocation failure. */
char *axia_display_config_json(const Conf *conf, int capture_all);
/* 0 loaded, 1 missing/unreadable/empty, -1 invalid; outputs change only on success. */
int axia_display_config_load(const char *path, Conf *out, int *capture_all);
/* Atomic replacement, 0 on success. */
int axia_display_config_store(const char *path, const Conf *conf, int capture_all);

#endif
