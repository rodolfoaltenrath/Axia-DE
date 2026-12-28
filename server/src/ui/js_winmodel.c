/* js_winmodel.c — the window manager in Rust (winmodel_ffi.h, rust/axia-shell/src/winmodel).
 *
 *   lord.winmodel(op, json) → json       the pure rules (sdk/winmodel.js). Stateless, so isolated apps'
 *                                        processes have it too.
 *   lord.windowList.call(op, json) → json  the windows of this context (sdk/windows.js): the session's,
 *                                        or an isolated app's own; freed with the context.
 * A refused call throws a TypeError with Rust's reason. */
#include "js_winmodel.h"
#include "winmodel_ffi.h"

#include <string.h>

static JSClassID list_class;

AxiaWindows *js_windows_borrow(JSContext *c, JSValueConst object) {
    return JS_GetOpaque2(c, object, list_class);
}

static void list_finalize(JSRuntime *rt, JSValue v) {
    (void)rt;
    axia_windows_free(JS_GetOpaque(v, list_class));
}

/* state: the session's windows, or NULL for the pure rules */
static JSValue run(JSContext *c, AxiaWindows *state, int argc, JSValueConst *argv) {
    if (argc < 2 || !JS_IsString(argv[0]) || !JS_IsString(argv[1]))
        return JS_ThrowTypeError(c, "lord.winmodel expects an op and a JSON array");
    size_t oplen = 0, len = 0;
    const char *op = JS_ToCStringLen(c, &oplen, argv[0]);
    if (!op) return JS_EXCEPTION;
    const char *json = JS_ToCStringLen(c, &len, argv[1]);
    if (!json) { JS_FreeCString(c, op); return JS_EXCEPTION; }
    char *out = NULL;
    int rc = oplen >= 64 || strlen(op) != oplen ? -1
           : state ? axia_windows_call(state, op, json, len, &out) : axia_winmodel_call(op, json, len, &out);
    JS_FreeCString(c, json);
    JS_FreeCString(c, op);
    JSValue r = rc == 0 && out ? JS_NewString(c, out)
              : JS_ThrowTypeError(c, "%s", out ? out : "lord.winmodel: invalid op");
    axia_winmodel_free(out);
    return r;
}

static JSValue f_call(JSContext *c, JSValueConst t, int argc, JSValueConst *argv) {
    (void)t;
    return run(c, NULL, argc, argv);
}

static JSValue f_list_call(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? run(c, s, argc, argv) : JS_EXCEPTION;
}
static JSValue f_bind_fx(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    int32_t node = 0, plan = 0;
    if (argc < 2 || !JS_IsString(argv[0]) || JS_ToInt32(c, &node, argv[1])) return JS_FALSE;
    if (argc > 2 && JS_ToInt32(c, &plan, argv[2])) return JS_FALSE;
    size_t length = 0;
    const char *id = JS_ToCStringLen(c, &length, argv[0]);
    if (!id) return JS_EXCEPTION;
    int bound = length <= 512 && strlen(id) == length && axia_windows_bind_fx(s, id, node, plan);
    JS_FreeCString(c, id);
    return JS_NewBool(c, bound);
}
static JSValue f_frame_visibility(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_NewBool(c, axia_windows_frame_visibility(s)) : JS_EXCEPTION;
}
static JSValue f_frame_grips(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_NewBool(c, axia_windows_frame_grips(s)) : JS_EXCEPTION;
}
static JSValue f_frame_overview_input(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_NewBool(c, axia_windows_frame_overview_input(s)) : JS_EXCEPTION;
}
static JSValue f_frame_geometry(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_NewBool(c, axia_windows_frame_geometry(s)) : JS_EXCEPTION;
}
static JSValue f_frame_snap_preview(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_TRUE : JS_EXCEPTION;
}
static JSValue f_frame_fallback_move(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_TRUE : JS_EXCEPTION;
}
static JSValue f_dock_preview_selection(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    (void)argc; (void)argv;
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    return s ? JS_TRUE : JS_EXCEPTION;
}
static JSValue f_frame_move_plan(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    if (argc < 1 || !JS_IsString(argv[0])) return JS_NULL;
    size_t length = 0;
    const char *id = JS_ToCStringLen(c, &length, argv[0]);
    if (!id) return JS_EXCEPTION;
    int allow_snap = argc > 1 && JS_ToBool(c, argv[1]) > 0;
    char *plan = length <= 512 && strlen(id) == length ? axia_windows_frame_move_plan(s, id, allow_snap) : NULL;
    JS_FreeCString(c, id);
    if (!plan) return JS_NULL;
    JSValue result = JS_ParseJSON(c, plan, strlen(plan), "<frame-move-plan>");
    axia_winmodel_free(plan);
    return result;
}
static JSValue f_start_frame_move(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    if (argc < 2 || !JS_IsString(argv[0]) || !JS_IsString(argv[1])) return JS_NULL;
    size_t id_len = 0, stamp_len = 0;
    const char *id = JS_ToCStringLen(c, &id_len, argv[0]);
    if (!id) return JS_EXCEPTION;
    const char *stamp = JS_ToCStringLen(c, &stamp_len, argv[1]);
    if (!stamp) { JS_FreeCString(c, id); return JS_EXCEPTION; }
    int snap = argc > 2 && JS_ToBool(c, argv[2]) > 0;
    char *reply = id_len <= 512 && strlen(id) == id_len
        ? axia_windows_start_frame_move(s, id, stamp, stamp_len, snap) : NULL;
    JS_FreeCString(c, stamp);
    JS_FreeCString(c, id);
    if (!reply) return JS_NULL;
    JSValue result = JS_ParseJSON(c, reply, strlen(reply), "<start-frame-move>");
    axia_winmodel_free(reply);
    return result;
}
static JSValue f_begin_frame_move(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    if (argc < 1 || !JS_IsString(argv[0])) return JS_FALSE;
    size_t length = 0;
    const char *id = JS_ToCStringLen(c, &length, argv[0]);
    if (!id) return JS_EXCEPTION;
    int started = length <= 512 && strlen(id) == length && axia_windows_begin_frame_move(s, id);
    JS_FreeCString(c, id);
    return JS_NewBool(c, started);
}
static JSValue f_start_frame_resize(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    int32_t edges = 0;
    if (argc < 3 || !JS_IsString(argv[0]) || JS_ToInt32(c, &edges, argv[1]) || !JS_IsString(argv[2])) return JS_NULL;
    size_t id_len = 0, stamp_len = 0;
    const char *id = JS_ToCStringLen(c, &id_len, argv[0]);
    if (!id) return JS_EXCEPTION;
    const char *stamp = JS_ToCStringLen(c, &stamp_len, argv[2]);
    if (!stamp) { JS_FreeCString(c, id); return JS_EXCEPTION; }
    char *reply = id_len <= 512 && strlen(id) == id_len
        ? axia_windows_start_frame_resize(s, id, edges, stamp, stamp_len) : NULL;
    JS_FreeCString(c, stamp);
    JS_FreeCString(c, id);
    if (!reply) return JS_NULL;
    JSValue result = JS_ParseJSON(c, reply, strlen(reply), "<start-frame-resize>");
    axia_winmodel_free(reply);
    return result;
}
static JSValue f_begin_frame_resize(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
    AxiaWindows *s = JS_GetOpaque2(c, self, list_class);
    if (!s) return JS_EXCEPTION;
    int32_t edges = 0;
    if (argc < 2 || !JS_IsString(argv[0]) || JS_ToInt32(c, &edges, argv[1])) return JS_FALSE;
    size_t length = 0;
    const char *id = JS_ToCStringLen(c, &length, argv[0]);
    if (!id) return JS_EXCEPTION;
    int started = length <= 512 && strlen(id) == length && axia_windows_begin_frame_resize(s, id, edges);
    JS_FreeCString(c, id);
    return JS_NewBool(c, started);
}

void js_winmodel_register(JSContext *c, JSValue lord) {
    JS_SetPropertyStr(c, lord, "winmodel", JS_NewCFunction(c, f_call, "winmodel", 2));
}

void js_windows_register(JSContext *c, JSValue lord) {
    if (!list_class) JS_NewClassID(&list_class);
    JSClassDef def = { .class_name = "AxiaWindows", .finalizer = list_finalize };
    JS_NewClass(JS_GetRuntime(c), list_class, &def);
    JSValue o = JS_NewObjectClass(c, list_class);
    JS_SetOpaque(o, axia_windows_new());
    JS_SetPropertyStr(c, o, "call", JS_NewCFunction(c, f_list_call, "call", 2));
    JS_SetPropertyStr(c, o, "bindFx", JS_NewCFunction(c, f_bind_fx, "bindFx", 3));
    JS_SetPropertyStr(c, o, "frameVisibility", JS_NewCFunction(c, f_frame_visibility, "frameVisibility", 0));
    JS_SetPropertyStr(c, o, "frameGrips", JS_NewCFunction(c, f_frame_grips, "frameGrips", 0));
    JS_SetPropertyStr(c, o, "frameOverviewInput", JS_NewCFunction(c, f_frame_overview_input, "frameOverviewInput", 0));
    JS_SetPropertyStr(c, o, "frameGeometry", JS_NewCFunction(c, f_frame_geometry, "frameGeometry", 0));
    JS_SetPropertyStr(c, o, "frameSnapPreview", JS_NewCFunction(c, f_frame_snap_preview, "frameSnapPreview", 0));
    JS_SetPropertyStr(c, o, "frameFallbackMove", JS_NewCFunction(c, f_frame_fallback_move, "frameFallbackMove", 0));
    JS_SetPropertyStr(c, o, "dockPreviewSelection", JS_NewCFunction(c, f_dock_preview_selection, "dockPreviewSelection", 0));
    JS_SetPropertyStr(c, o, "frameMovePlan", JS_NewCFunction(c, f_frame_move_plan, "frameMovePlan", 2));
    JS_SetPropertyStr(c, o, "startFrameMove", JS_NewCFunction(c, f_start_frame_move, "startFrameMove", 3));
    JS_SetPropertyStr(c, o, "beginFrameMove", JS_NewCFunction(c, f_begin_frame_move, "beginFrameMove", 1));
    JS_SetPropertyStr(c, o, "beginFrameResize", JS_NewCFunction(c, f_begin_frame_resize, "beginFrameResize", 2));
    JS_SetPropertyStr(c, o, "startFrameResize", JS_NewCFunction(c, f_start_frame_resize, "startFrameResize", 3));
    JS_SetPropertyStr(c, lord, "windowList", o);
}
