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

// The formants moved by `factor` as the sound's stretched, its pitch left where it was: a shift
// stretches with them moved the other way, then resamples, so they end where they were. The
// library guesses each window's fundamental for the envelope it reads them from.
void vt_stretch_set_formant_factor(Stretch *stretch, float factor) {
	stretch->setFormantFactor(factor, false);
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

// The live stretcher, one per voice that stretches spectrally as it plays (#290): made and set up
// off the audio thread, where it allocates all it ever will, then started again for each note
// with `vt_live_start`, which reseeds it and seeks the input so the output starts on the note's
// first frame. It splits each window's work across the frames between windows, so no one block
// of audio carries a whole window's FFTs.

namespace {

// The random numbers a live stretcher draws, from an engine kept beside it rather than inside,
// so a note can reseed it: the library keeps its engine private and seeds it only as it's made.
// It's the same engine the offline stretcher uses, so a seed gives the same numbers in both.
struct LiveRandom {
	using result_type = std::default_random_engine::result_type;
	static constexpr result_type min() { return std::default_random_engine::min(); }
	static constexpr result_type max() { return std::default_random_engine::max(); }

	// Which engine the next one made draws from: set just before the stretcher is made, as
	// the library makes its engine from a `long` it hands on.
	static thread_local std::default_random_engine *next;

	explicit LiveRandom(long) : engine(next) {}
	result_type operator()() { return (*engine)(); }

	std::default_random_engine *engine;
};

thread_local std::default_random_engine *LiveRandom::next = nullptr;

using LiveStretch = signalsmith::stretch::SignalsmithStretch<float, LiveRandom>;

}

struct VtLive {
	std::default_random_engine random;
	LiveStretch *stretch = nullptr;

	~VtLive() { delete stretch; }
};

extern "C" {

VtLive *vt_live_new(int channels, int block, int interval, int split) {
	try {
		auto live = new VtLive();
		LiveRandom::next = &live->random;
		live->stretch = new LiveStretch(0);
		LiveRandom::next = nullptr;
		live->stretch->configure(channels, block, interval, split != 0);
		// The library's saved copies of its input and output are filled first as it resets,
		// so it's done here, where allocating is allowed.
		live->stretch->reset();
		return live;
	} catch (...) {
		return nullptr;
	}
}

void vt_live_free(VtLive *live) {
	delete live;
}

int vt_live_input_latency(const VtLive *live) {
	return live->stretch->inputLatency();
}

int vt_live_output_latency(const VtLive *live) {
	return live->stretch->outputLatency();
}

int vt_live_seek_length(const VtLive *live, float playback_rate) {
	return live->stretch->outputSeekLength(playback_rate);
}

// Reseed it and seek: `length` frames of input, from `vt_live_seek_length`, so the next frame out
// of `vt_live_process` is the first of them.
int vt_live_start(VtLive *live, uint64_t seed, const float *const *inputs, int length) {
	try {
		live->random.seed(static_cast<std::default_random_engine::result_type>(seed));
		live->stretch->outputSeek(inputs, length);
		return 1;
	} catch (...) {
		return 0;
	}
}

void vt_live_set_transpose(VtLive *live, float factor) {
	live->stretch->setTransposeFactor(factor);
}

int vt_live_process(
	VtLive *live,
	const float *const *inputs, int input_length,
	float *const *outputs, int output_length
) {
	try {
		live->stretch->process(inputs, input_length, outputs, output_length);
		return 1;
	} catch (...) {
		return 0;
	}
}

}
