# Haruhi 1.0

`haruhi-intelligence-1.0` is Kotozumi’s local Rust engine for reading assistance. It uses Asakura’s Sudachi.rs segmentation, Tsukasa’s dictionary entries, local reading history and cached vocabulary data. It adds no neural weights, remote requests or new services.

## Look up a word

Hover with the configured key in the focused game or use dictionary lookup in the Reader. When Haruhi recognizes a clue, it displays the Japanese context and moves the likely reading or sense to the top. The selected text stays anchored to the original characters. Alternative entries remain available in the Reader.

| Dialogue | Clue | Preferred interpretation |
|---|---|---|
| ドアが開いた。 | ドアが | 開く (あく), the door opened |
| 本を開いた。 | 本を | 開く (ひらく), someone opened a book |
| 会議を開く。 | 会議を | 開く (ひらく), hold a meeting |
| 音楽を聞く。 | 音楽を | 聞く, listen |
| 先生に聞いた。 | 先生に | 聞く, ask |

A small set of explicit Japanese collocations handles common ambiguities. For other verbs following a noun and を, Haruhi can compare the noun’s English gloss with parenthetical examples in the verb definitions. It requires one matching sense. This extra check uses an indexed local dictionary query. The original order remains when evidence is missing or ambiguous. Complete dictionary expressions retain priority. Clues are estimates, especially with OCR errors or imported dictionaries in other languages.

## Review one novel

1. Bind the Reader to a novel or launch it from the library. Open **Haruhi 1.0 · Study this novel**.
2. Expand a possible name to see its reading and an example. Counts show distinct saved lines containing the same lemma. Proper nouns and nouns followed by honorifics are clues, so places and titles can appear too.
3. Review the highlighted examples and choose **Save for mining**. This adds the sentence to the local queue. Send it to Anki separately from **Saved for mining**.
4. Choose **Refresh** after reading more lines. The panel also refreshes when reopened or when vocabulary changes.

The report reads up to 300 recent saved lines of at most 8 KiB each, across sessions of the selected novel. It derives up to 20 names and eight suggestions from that history. No separate character database is stored or synced. Removing history removes that evidence on refresh. Older lines outside the window are forgotten.

A word must occur in at least two distinct lines. Inflections count toward the same lemma. The shortlist rewards repetition and common Jiten VN ranks, falling back to global ranks and then repetition alone. The filter skips names, common function words, queued spellings, Anki entries and locally learned or ignored spellings. This conservative spelling filter can also hide an unfamiliar reading of a known word. The final check looks up the example again before saving. Recommendations never mark vocabulary as learned.
