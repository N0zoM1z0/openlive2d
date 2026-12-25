"""Classes of sounds: the vowels as 1 to 5, others for the alignment."""

import re

VOW = {}
for s, c in (
    ("aɑäɐʌæ", 1),
    ("iɪɨ", 2),
    ("uʊɯʉ", 3),
    ("eɛ", 4),
    ("oɔɒ", 5),
    ("əɜøœyʏɤɚɝ", 6),
):
    for ch in s:
        VOW[ch] = c
CON = {}
for s, c in (
    ("mnŋɲɳ", 7),
    ("lrɹɾɽwjʎɥɭʋ", 8),
    ("sʃfθxçhɕʂħɸ", 9),
    ("vzʒðbdɡgʑʐβɣ", 10),
    ("ptkʔqc", 0),
):
    for ch in s:
        CON[ch] = c


def fine(p):
    """A sound as [(letter, class)]; two for a gliding vowel."""
    p = re.sub("[ˈˌːˑ̯̞̃ᵝʲ_ʰ̪̩̥]", "", p)
    if not p:
        return [("", 0)]
    v = [(c, VOW[c]) for c in p if c in VOW]
    if v and p[0] in VOW:
        w = [v[0]] + [x for x in v[1:] if x[1] != v[0][1]]
        return w[:2]
    c = [(ch, CON[ch]) for ch in p if ch in CON]
    if not c:
        return v[:1] or [("?", 8)]
    if c[0][1] == 0 and len(c) > 1:
        return [c[0], c[1]]
    return c[:1] + v[-1:]
