// vimtracker's C interface to Signalsmith Stretch: the few calls an offline render needs, with
// the stretcher seeded so a render repeats bit for bit. Signalsmith Stretch 1.4.0 and Signalsmith
// Linear 0.6.4 are MIT, by Geraint Luff and Signalsmith Audio: see the LICENSE files beside them.
//
// No call lets a C++ exception out: each catches it and says it failed.

#include "signalsmith-stretch.h"

#include <cstdint>

using Stretch = signalsmith::stretch::SignalsmithStretch<float>;

extern "C" {

Stretch *vt_stretch_new(int channels, int block, int interval, uint64_t seed) {
	try {
		auto stretch = new Stretch(static_cast<long>(seed));
		stretch->configure(channels, block, interval, false);
		return stretch;
	} catch (...) {
		return nullptr;
	}
}

void vt_stretch_free(Stretch *stretch) {
	delete stretch;
}

int vt_stretch_output_seek_length(const Stretch *stretch, float playback_rate) {
	return stretch->outputSeekLength(playback_rate);
}

void vt_stretch_set_transpose(Stretch *stretch, float factor) {
	stretch->setTransposeFactor(factor);
}

void vt_stretch_set_formant(Stretch *stretch, float factor, int compensate_pitch, float base) {
	stretch->setFormantFactor(factor, compensate_pitch != 0);
	stretch->setFormantBase(base);
}

int vt_stretch_output_seek(Stretch *stretch, const float *const *inputs, int length) {
	try {
		stretch->outputSeek(inputs, length);
		return 1;
	} catch (...) {
		return 0;
	}
}

int vt_stretch_process(
	Stretch *stretch,
	const float *const *inputs, int input_length,
	float *const *outputs, int output_length
) {
	try {
		stretch->process(inputs, input_length, outputs, output_length);
		return 1;
	} catch (...) {
		return 0;
	}
}

int vt_stretch_flush(Stretch *stretch, float *const *outputs, int length, float playback_rate) {
	try {
		stretch->flush(outputs, length, playback_rate);
		return 1;
	} catch (...) {
		return 0;
	}
}

}
