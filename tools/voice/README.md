# How the network that hears vowels was trained

`crates/play/src/speech.txt` holds a small network of our own: from the
spectrum of a moment of speech to one of silence, a, i, u, e, o. These scripts
made it. They need numpy (2.5), `espeakng-loader` (0.2.4), `pyopenjtalk-plus`
(0.4.1.post11), `ffmpeg` and
[LibriSpeech dev-clean-2](https://www.openslr.org/31/) (CC BY 4.0), unpacked
into a folder `libri`. Nothing of these is part of the repository. Run them in
that folder's parent, with `PYTHONPATH` set to this one:

```sh
python gather.py          # sentences by espeak-ng            -> espeak.pkl
python libri.py           # recordings and their sounds       -> libri.pkl
python align.py           # when each sound is spoken         -> aligned.pkl
python japanese.py        # sentences by Open JTalk, aligned  -> jtalk.pkl
python train.py 32 -4,0,4 # 32 units, 40 ms before and after  -> net.npz
python check.py           # rows of vowels in other sentences
python export.py          # -> speech.txt
```

One core and about a quarter of an hour are enough. Results are in
`docs/reverse-engineering/23-motion-sync.md`, part 7.
