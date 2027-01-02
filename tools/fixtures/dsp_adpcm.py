"""DSP-ADPCM."""

import random

from .common import save
from ._dsp import dsp_as_cstm, dsp_file, dsp_frames, dsp_reference


def dsp_adpcm_fixtures():
    rng = random.Random(13)
    samples = 14 * 300 + 5
    # Coefficients with fractions, for vgmstream.
    coefs = [c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))]
    history = [1234, -567]
    data = save("round.dsp", dsp_file(samples, coefs, history, dsp_frames(rng, samples)))
    save("round.dsp.pcm", dsp_reference("vgmstream", "round.dsp", data))
    # Whole multiples of 2048, on which both decoders must agree.
    coefs = [2048 * c for c in (0, 0, 1, 0, 2, -1, 1, -1, -1, 0, 0, 1, -2, -1, 1, 1)]
    frames = dsp_frames(rng, samples)
    data = save("whole.dsp", dsp_file(samples, coefs, history, frames))
    pcm = save("whole.dsp.pcm", dsp_reference("vgmstream", "whole.dsp", data))
    assert dsp_reference("ffmpeg", "whole.bcstm", dsp_as_cstm(samples, coefs, history, frames)) == pcm


dsp_adpcm_fixtures()
