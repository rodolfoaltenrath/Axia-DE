/* Compatibility transport for shell clients. Collection and policy live in Rust. */
#include "js_monitor.h"
#include <string.h>
extern char *axia_monitor_request(const char *);
extern void axia_monitor_reply_free(char *);
extern int axia_disk_alert_fd(void);
extern int axia_net_status_fd(void);
extern void axia_net_status_enable(int);
extern void axia_net_status_panel(int);
extern char *axia_net_status_snapshot(void);
extern void axia_net_status_free(char *);
static JSValue status_enable(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self; axia_net_status_enable(argc && JS_ToBool(ctx, argv[0]) > 0); return JS_UNDEFINED;
}
static JSValue status_panel(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self; axia_net_status_panel(argc && JS_ToBool(ctx, argv[0]) > 0); return JS_UNDEFINED;
}
static JSValue status_snapshot(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv) {
    (void)self; (void)argc; (void)argv;
    char *json = axia_net_status_snapshot();
    if (!json) return JS_NULL;
    JSValue result = JS_ParseJSON(ctx, json, strlen(json), "<network-status>");
    axia_net_status_free(json); return result;
}
static const char *methods[] = {
    "netTotals", "start", "stop", "want", "sample", "processes", "connections", "info",
    "map", "mapFrame", "detail", "detailInfo", "signal", "watchDisks", "diskTemps",
    "wantVoltage", "voltage", "historyEnable", "history", "historyClear", "thermalWatch"
};
static JSValue request(JSContext *ctx, JSValueConst self, int argc, JSValueConst *argv, int magic) {
    (void)self;
    JSValue input = JS_NewObject(ctx), args = JS_NewArray(ctx);
    JS_SetPropertyStr(ctx, input, "cmd", JS_NewString(ctx, methods[magic]));
    for (int i = 0; i < argc; i++) JS_SetPropertyUint32(ctx, args, i, JS_DupValue(ctx, argv[i]));
    JS_SetPropertyStr(ctx, input, "args", args);
    JSValue encoded = JS_JSONStringify(ctx, input, JS_UNDEFINED, JS_UNDEFINED);
    JS_FreeValue(ctx, input);
    if (JS_IsException(encoded)) return encoded;
    const char *json = JS_ToCString(ctx, encoded);
    JS_FreeValue(ctx, encoded);
    if (!json) return JS_EXCEPTION;
    char *reply = axia_monitor_request(json);
    JS_FreeCString(ctx, json);
    if (!reply) return JS_ThrowOutOfMemory(ctx);
    JSValue result = JS_ParseJSON(ctx, reply, strlen(reply), "<rust-monitor>");
    axia_monitor_reply_free(reply);
    return result;
}
void js_monitor_register(JSContext *ctx, JSValue lord, const char *assets_dir) {
    (void)assets_dir;
    char *reply = axia_monitor_request("{\"cmd\":\"reset\"}");
    axia_monitor_reply_free(reply);
    JSValue object = JS_NewObject(ctx);
    for (unsigned i = 0; i < sizeof methods / sizeof methods[0]; i++)
        JS_SetPropertyStr(ctx, object, methods[i], JS_NewCFunctionMagic(ctx, request, methods[i], 0, JS_CFUNC_generic_magic, i));
    JS_SetPropertyStr(ctx, object, "statusNative", JS_NewBool(ctx, axia_net_status_fd() >= 0));
    JS_SetPropertyStr(ctx, object, "thermalNative", JS_NewBool(ctx, axia_disk_alert_fd() >= 0));
    JS_SetPropertyStr(ctx, object, "statusEnable", JS_NewCFunction(ctx, status_enable, "statusEnable", 1));
    JS_SetPropertyStr(ctx, object, "statusPanel", JS_NewCFunction(ctx, status_panel, "statusPanel", 1));
    JS_SetPropertyStr(ctx, object, "statusSnapshot", JS_NewCFunction(ctx, status_snapshot, "statusSnapshot", 0));
    JS_SetPropertyStr(ctx, lord, "monitor", object);
}
