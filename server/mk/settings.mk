# Settings' hardware pages (src/hw, docs/SETTINGS.md): displays (EDID, modes, Night Light),
# Bluetooth (BlueZ over our own D-Bus client), battery and power, date and time, default apps.
# Objects are added to axia-server as extra prerequisites ($^ in its link rule takes them).
HW_SRC := src/hw/display.c \
          src/ui/js_hw.c \
          src/sysreport/hwsnap.c \
          src/ui/js_fan.c
HW_HDR := $(wildcard src/hw/*.h) src/apps.h $(wildcard src/sysreport/*.h) $(wildcard src/fan/*.h) src/ui/js_hw.h src/ui/js_fan.h src/kms.h src/vault/dbus.h
HW_OBJ := $(HW_SRC:src/%.c=build/obj/%.o)
$(HW_OBJ): $(HW_HDR)
build/axia-server: $(HW_OBJ)
# pure parts: EDID, mode selection, mimeapps.list, globs2 and admin validators.
# Night Light math and ABI coverage run in the Rust test-night target.
test test-platform: build/display-edid-test
build/display-edid-test: tests/display_edid_test.rs src/hw/edid.h src/hw/modes.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
test test-platform: build/display-identity-test
build/display-identity-test: tests/display_identity_test.rs src/hw/display_identity.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
test test-platform: build/display-backlight-test
build/display-backlight-test: tests/display_backlight_test.rs src/hw/display_backlight.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
test test-platform: build/display-list-test
build/display-list-test: tests/display_list_test.rs src/hw/display.c src/hw/display_json.h $(HW_HDR) build/gen/profile.h $(CODEC_LIB)
	@mkdir -p build
	$(CC) $(CPPFLAGS) $(CFLAGS) $(WARN) -std=c11 -fPIC -ffunction-sections -fdata-sections -c src/hw/display.c -o build/display-list-host.o
	$(RUSTC) --edition=2021 --test $< -C link-arg=build/display-list-host.o -C link-arg=$(abspath $(CODEC_LIB)) -C link-arg=-lm -o $@
	./$@ || { rm -f $@; exit 1; }
test: build/display-config-test
build/display-config-test: tests/display_config_test.rs src/hw/display_config.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 -o $@ $< -L native=$(abspath $(dir $(CODEC_LIB)))
	./$@ || { rm -f $@; exit 1; }
test: build/settings-hw-test
build/settings-hw-test: tests/settings_hw_test.c src/hw/hw_admin.c $(HW_HDR) src/bench/boottest.h $(RUST_LIB) $(BENCH_LIB)
	@mkdir -p build
	$(CC) $(CPPFLAGS) $(CFLAGS) $(WARN) -std=c11 -o $@ tests/settings_hw_test.c src/hw/hw_admin.c $(RUST_LIB) $(BENCH_LIB) $(RUST_NATIVE_LIBS) -ldl -lpthread -lm
	./$@ || { rm -f $@; exit 1; }
# Rust integration exercises BlueZ parsing against the existing D-Bus wire codec.
test: build/bt-test
build/bt-test: tests/bt_test.rs build/hardware-start-dbus.o $(HW_HDR) $(RUST_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test -C link-arg=build/hardware-start-dbus.o -L native=$(dir $(abspath $(RUST_LIB))) -o $@ $<
	./$@ || { rm -f $@; exit 1; }
# power_supply, uevents, the Store's hardware facts and the browsers' title bar switch live in
# rust/axia-hw (src/hw/{power,uevent,hwscan,brframe}.h are their C ABI); their tests are cargo tests there
# Rust idle-state integration with the C host and a simulated DPMS backend.
test: build/display-idle-test
build/display-idle-test: tests/display_idle_test.rs src/hw/display.c src/hw/display_idle.h $(HW_HDR) build/gen/profile.h $(CODEC_LIB)
	@mkdir -p build
	$(CC) $(CPPFLAGS) $(CFLAGS) $(WARN) -std=c11 -fPIC -ffunction-sections -fdata-sections -c src/hw/display.c -o build/display-idle-host.o
	$(RUSTC) --edition=2021 --test $< -C link-arg=build/display-idle-host.o -C link-arg=$(abspath $(CODEC_LIB)) -C link-arg=-lm -o $@
	./$@ || { rm -f $@; exit 1; }
# Pixel-accurate Rust display rotation and input-coordinate ABI.
test: build/display-rotation-test
build/display-rotation-test: tests/display_rotation_test.rs src/hw/display.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
# Software Night Light tint uses the production Rust pixel loop.
test: build/display-tint-test
build/display-tint-test: tests/display_tint_test.rs src/hw/night.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
# Gamma selection and recovery with simulated display backends.
test: build/display-gamma-test
build/display-gamma-test: tests/display_gamma_test.rs src/hw/night.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test $< -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
# Night Light integration with simulated KMS heads and reentrant host callbacks.
test test-platform: build/display-light-test
build/display-light-test: tests/display_light_test.rs src/hw/display.c src/hw/night.h $(HW_HDR) build/gen/profile.h $(CODEC_LIB)
	@mkdir -p build
	$(CC) $(CPPFLAGS) $(CFLAGS) $(WARN) -std=c11 -fPIC -ffunction-sections -fdata-sections -c src/hw/display.c -o build/display-light-host.o
	$(RUSTC) --edition=2021 --test $< -C link-arg=build/display-light-host.o -C link-arg=$(abspath $(CODEC_LIB)) -C link-arg=-lm -o $@
	./$@ || { rm -f $@; exit 1; }
