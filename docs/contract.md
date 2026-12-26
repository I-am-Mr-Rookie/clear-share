# API contract

JSON over HTTP. Every error is `{"error": "<plain sentence for Nasrin>"}` with a 4xx or 5xx status, and changes nothing.
A desk belongs to a random `id` in the page address. There is no login.

| Request | Body | Answer |
|---|---|---|
| `GET /health` | | `{"ok": true, "commit": "..."}` |
| `POST /api/desks` | multipart `desk` = zip | `{"id": "..."}` at once; reading goes on in the background |
| `GET /api/desks/{id}` | | the **State** below. The page asks every 2 s while `reading` is not empty |
| `POST /api/desks/{id}/reset` | | State as it was when uploaded |
| `POST /api/desks/{id}/day` | `{"day": 3}` | State |
| `POST /api/desks/{id}/checks/{check_id}` | `{"status": "started" \| "back"}` | State |
| `POST /api/desks/{id}/papers` | multipart `given_by`, `received_on`, `kind`, `text`, optional `photo`, `file_id`, `check_id` | State |
| `POST /api/desks/{id}/papers/{doc_id}/retry` | | State |
| `PATCH /api/desks/{id}/facts/{fact_id}` | any of the fact's fields, or `{"removed": true}` | State; the record says "corrected by Nasrin" |
| `POST /api/desks/{id}/papers/{doc_id}/photo` | form with `photo` | State; replaces the photo of a paper that could not be read |
| `POST /api/desks/{id}/circulars` | `{"from": "...", "text": "..."}` | `{"circular_id", "understood": "...", "can_apply": true, "refusal": null, "choices": [{"label", "changes", "week"}], "changes": [{"file_id", "before", "after"}], "week": null}`; nothing is applied yet. `week` holds the planned checks and calls before and after, or null if the plan stays the same |
| `POST /api/desks/{id}/circulars/{circular_id}/accept` | `{"choice": 0}` when there are choices | State; 409 if the desk changed after the circular was shown |
| `POST /api/desks/{id}/calls` | `{"person_id": "..."}` | `{"call_id", "link", "messages": [{"from": "bank", "text"}], "questions_left", "ended"}` |
| `GET /api/calls/{call_id}` | | the same call |
| `POST /api/calls/{call_id}/reply` | `{"text": "..."}` | the same call with the next message; when `ended`, the talk is a paper on the desk |
| `POST /api/desks/{id}/fail-next` | | `{"armed": true}`; the next AI request of this desk really goes to a dead address |
| `GET /api/desks/{id}/decisions.json` | | the export in section 5 of the brief |
| `GET /api/proof` | | `{"results": bench/results/proof.json, "notes": bench/results/notes.json}`, shown on the public proof page |

## State

```json
{
  "id": "x", "desk_id": "B", "day": 1, "assistant_days": 5, "calls_allowed": 3, "calls_used": 0,
  "reading": ["B-04"], "read": 20, "total": 21,
  "unread": [{"doc_id": "B-04", "reason": "The AI service took too long", "may_affect": ["B1"]}],
  "files": [{
    "file_id": "B1", "borrower": "...", "plot": "...", "price_per_decimal": 0, "requested": 0, "checks": [], "decision": "LEND|CHECK|DECLINE|PENDING",
    "result": "FileResult from src/engine.rs, or null while PENDING; its \"doubt\" says when the second reading differs", "problem": null, "next_check": null
  }],
  "plan": {
    "checks": [{"check_id": "...", "start_day": 1, "back_day": 3, "why": "..."}],
    "calls": [{"person_id": "...", "why": "..."}],
    "not_worth_it": [{"id": "...", "why": "..."}]
  },
  "papers": [{"doc_id": "...", "file_ids": [], "received_on": "...", "given_by": "...", "kind": "...", "text": "...", "transcript": null, "photo_url": null, "facts": []}],
  "people": [], "circulars": [], "check_status": {"B1-K1": "started"},
  "history": [{"at": "...", "what": "...", "doc_id": null, "changes": [{"file_id": "B1", "from": {}, "to": {}, "because": "exact words"}]}]
}
```

`FileResult`, `Claim`, `Evidence` and `Step` are the Rust structs in `src/engine.rs`, serialised as they are.
A file is `PENDING` with a null result while any unread or still-being-read paper could affect it.
