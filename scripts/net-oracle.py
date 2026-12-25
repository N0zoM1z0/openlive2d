#!/usr/bin/env python3
"""Lets onnxruntime run the networks of the reference on random numbers.

Usage: net-oracle.py FOLDER, with the .onnx files in it. Writes NAME.in.bin and
NAME.out.bin beside them, little-endian floats; the test of crates/net compares
its own results with them. Needs numpy and onnxruntime.
"""

import sys
from pathlib import Path

import numpy
import onnxruntime

options = onnxruntime.SessionOptions()
options.intra_op_num_threads = 1
for file in sorted(Path(sys.argv[1]).glob("*.onnx")):
    session = onnxruntime.InferenceSession(file, options, providers=["CPUExecutionProvider"])
    entry = session.get_inputs()[0]
    numbers = numpy.random.default_rng(1).normal(size=entry.shape).astype("<f4")
    result = session.run(None, {entry.name: numbers})[0]
    numbers.tofile(file.with_suffix(".in.bin"))
    result.astype("<f4").tofile(file.with_suffix(".out.bin"))
    print(file.name, entry.shape, "->", result.shape)
