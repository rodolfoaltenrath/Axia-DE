# Multi-display geometry is implemented in Rust and exposed through outputs.h.
test: build/outputs-test
build/outputs-test: tests/outputs_test.rs src/outputs.h src/canvas.h $(CODEC_LIB)
	@mkdir -p build
	$(RUSTC) --edition=2021 --test tests/outputs_test.rs -L native=$(abspath $(dir $(CODEC_LIB))) -o $@
	./$@ || { rm -f $@; exit 1; }
