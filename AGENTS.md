# Kotozumi project instructions

These instructions apply throughout this repository. Keep project documentation and code comments in English. Reply to the user in their language.

## Release changelogs

- For every new release, including patches and prereleases, review the changes since the previous published version. Check the release tag, commits, and any changes included in the release candidate.
- Before publishing, update `CHANGELOG.md` and include the changelog in the GitHub Release notes. List additions, improvements, fixes, removals, breaking changes, migrations, and known limitations where applicable. Describe user-visible effects and any required action.
- Keep pending changes under the unreleased heading until release. Preserve historical entries. Include the version, comparison baseline, and release date when publishing. In the final response, summarize the changelog and link to the full entry.

## Model and engine notifications

- Whenever you create, add, replace, or update a model or an engine, explicitly notify the user in the final response of that task, even if there is no release. This includes custom engines, third-party model weights, and fallback models.
- Give the display name, technical identifier, previous and new versions when available, purpose, origin, and what changed. Explain relevant effects on accuracy, latency, storage, dependencies, or setup. Report tests performed and flag anything unverified. If upstream supplies no version, use a revision or checksum when available.
- Distinguish project-owned code from third-party weights and identify experimental models that were tested but not shipped. For a rename or metadata-only change, say whether the weights changed. Include shipped changes in the release changelog.
- Version Nagato independently of Kotozumi. Use `Nagato X.Y` in the UI and `nagato-ocr-X.Y` in technical references. Read the current version from `src-tauri/nagato-ocr.version`. Preserve upstream model attribution and licenses.

## Component names

Use the display names in the UI and the identifiers in technical references. Keep the mapping in `src/lib/engines.ts` consistent with this list.

- Haruhi 1.0 (`haruhi-intelligence-1.0`) ranks dictionary senses, recalls names and recommends mining candidates locally.
- Miyuki (`miyuki-context`) handles contextual OCR correction within Nagato.
- Asakura (`asakura-seg`) handles Japanese segmentation and deinflection.
- Tsukasa (`tsukasa-dict`) provides offline dictionary lookup and furigana.
- Kyon (`kyon-telemetry`) tracks reading activity.
- Kagami (`kagami-sync`) synchronizes profiles across devices.
