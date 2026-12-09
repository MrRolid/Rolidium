# The answer about the newest version

`GET https://rolidium.com/api/version.json?v=<version>&os=<os>&osv=<system>` (see [PRIVACY.md](PRIVACY.md)) is answered with one JSON object of at most 16 kB:

```json
{
  "latest": "0.4.2",
  "released": "2026-11-20",
  "prerelease": "0.5.0-rc.2",
  "prerelease_released": "2026-12-08"
}
```

| Field | Required | Meaning |
|---|---|---|
| `latest` | yes | The newest **release**: numbers and dots only (`0.4.2`, two to four numbers). |
| `released` | no | The date of that release: at most 32 characters of digits, letters and `-:. `. |
| `prerelease` | no | The newest **release candidate** (`0.5.0-rc.2`). Leave it out, or set it to `null`, when there is none or when it is older than `latest`. |
| `prerelease_released` | no | The date of that release candidate, in the form of `released`. The server sends it; the program does not need it and does not read it (as every other field, it is ignored). |

Every other field is ignored. A version is ordered as `0.5.0-dev.n < 0.5.0-rc.1-dev.n < 0.5.0-rc.1 < 0.5.0-rc.2-dev.n < 0.5.0-rc.2 < 0.5.0`.

**Who is offered what.** A release build (`0.4.1`) is offered `latest` when it is newer. A release candidate or a development build (`0.5.0-rc.1`, `0.5.0-rc.2-dev.400`) is offered the newer of
`latest` and `prerelease`. A version the person skipped (by its exact text) is not offered again; the other entry still is.

**Older versions.** 0.4.1 to 0.5.0-rc.1 read `latest` and `released` only, and refuse an answer whose `latest` is not numbers and dots (the answer is then only written to their log). So `latest` must always
be a release, never a release candidate: those versions keep getting the newest release, and they do not see `prerelease`. An answer with only `latest` (and `released`) is understood by every version,
as before.
