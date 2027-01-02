# Changelog

## 0.3.0

Breaking: `NitroFile::open` is `NitroFile::parse`, with the extension trait `NitroFileExt::as_nitro_file`. Nothing else changes for callers.

## 0.2.0

Breaking: a last section whose stored size runs past the end of the file is now cut to the end of the file instead of giving an error, and `Section::truncated` says so. `Section` has a new field and is `#[non_exhaustive]`. New: `Section::whole` and `NitroFile::require_whole`, for formats that need the whole section (an archive, a table): a truncated one is an error. `Section::payload`, `NitroFile::find_section` and `require_section`. Nothing else is relaxed: a section that is not the last must fit, and a size below 8 or a start outside the file is still an error. The reasons and the real-file counts are in the crate documentation.

## 0.1.0

First version: `NitroFile`, `Section` and `payload`.
