# Local agent interface

Start `target/release/axiom serve` as a child process. Use `target/release/axiom.exe` on Windows. A client needs the executable's absolute path and the single argument `serve`. Use stdin and stdout for newline-delimited UTF-8 JSON-RPC. The process exits on EOF. There is no network listener, model dependency or API key. No client configuration is installed.

## First transaction

The following requests form one input stream. In an interactive client, wait for initialization before sending the notification. Check each revision before using it in a later request.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"example","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"create_scene","arguments":{"session":"sample","source":"param width=80mm\nblock=box(width,20mm,30mm)"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"apply_transaction","arguments":{"session":"sample","revision":0,"changes":{"width":"100mm"}}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"compare_revisions","arguments":{"session":"sample"}}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"render_preview","arguments":{"session":"sample","quad":true,"width":320,"height":192,"seed":27}}}
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"close_scene","arguments":{"session":"sample","revision":1}}}
```

Use `result.structuredContent` for JSON and check `result.isError`. Most scene tools return session, revision and result fields. Protocol errors use JSON-RPC error objects. Unknown tools and schema failures return −32602. Execution failures carry a diagnostic and leave the model intact. IDs may be integers or strings. Notifications produce no response.

## Tools

| Tool | Inputs and result |
| --- | --- |
| spec | Optional topic geometry, constraints or render. Returns the focused reference. |
| create_scene | Unique session name up to 64 characters, source and optional unit-bearing literal changes. Parses, solves and screens before publication. |
| inspect_scene | Session and optional offset. Returns up to 32 object names and 32 parameters, counts and solver errors. |
| query_object | Session, object name and optional anchor. Returns metadata, world anchor and mesh report. |
| proximity | Session and distinct names a and b. Returns distance, closest features and containment. |
| apply_transaction | Session, revision and a nonempty changes object. Values are strings, for example `"2m"`. Commits the whole batch or retains the previous scene. |
| history | Session, revision and action undo or redo. Up to 16 edits in memory. Successful operations increase the current revision. |
| checkpoint | Session, revision, name and action save, restore or remove. Saving pins a solved snapshot. Restoring publishes a fresh revision. |
| list_checkpoints | Session. Returns the names and original revision numbers. |
| compare_revisions | Session and optional from, to and offset. Endpoints are checkpoint names. With neither, compares previous to current. With only one name the other endpoint is current. |
| solve | Session and optional details flag and offset. Reads solved constraints for this revision. Edits already ran the solver. |
| validate | Session and optional offset. Reports the publication checks and rechecks f32 clearances. Use proximity for additional pairs. Wall thickness remains unchecked. |
| render_preview | Session, optional pass, quad, width, height, azimuth, elevation, samples and gpu. Both backends accept exposure, studio, floor and fov. CPU also accepts seed, bounces, denoise, aperture, adaptive and min_samples. CPU responses include sample counts. Second content block carries base64 PNG. GPU runs offscreen. |
| repair_proposal | Standalone positions in metres and zero-based triangles. Returns a dry run with input face indices, before and after checks and rejection reason. No vertex motion or automatic application. |
| export_asset | Session and format glb or obj. The second content block embeds a resource with base64 blob. No host output path. |
| close_scene | Session and revision. Releases the model and history. |

## Revisions and pages

Each scene holds up to eight case-sensitive checkpoint names of 1–64 characters. Duplicate saves and stale revisions fail. Save and remove leave the design revision and undo stack unchanged. Restore publishes a new revision with the saved settings, solved meshes and caches. Undo can reverse the restore. A named checkpoint survives ordinary history eviction. Removing a name releases that reference even if another snapshot still holds the geometry.

For example, after creating a session called `desk` with the table source, supply these name and argument pairs to tools/call.

```json
[
  {"name":"checkpoint","arguments":{"session":"desk","revision":0,"action":"save","name":"original"}},
  {"name":"apply_transaction","arguments":{"session":"desk","revision":0,"changes":{"width":"2m"}}},
  {"name":"checkpoint","arguments":{"session":"desk","revision":1,"action":"save","name":"wide"}},
  {"name":"compare_revisions","arguments":{"session":"desk","from":"original","to":"wide"}},
  {"name":"checkpoint","arguments":{"session":"desk","revision":1,"action":"restore","name":"original"}}
]
```

For inspect_scene, compare_revisions, solve with details and validate, pass `result.next_offset` back as `offset` until null. Each category has up to 32 entries at the same offset. Verify the revision stays stable between pages. A rejected constraint edit returns up to 32 violated translation rows when present and up to 32 angular rows ordered by absolute residual. Original counts indicate truncation. A failed proposal is never published.

## Transport limits and cancellation

A connection permits four live scenes, each with its own revision counter starting at zero. Stale writes return STALE_REVISION. After closing a name, creating another session with that name starts a new history. Keep names distinct if multiple tasks share the same transport.

Messages are capped at 4 MiB including newline, sources at 1 MiB. Previews are at most 1024 pixels per side and 64 CPU samples or 1 or 4 GPU samples. The ordinary renderer limits still apply. Inline exports are capped at 8 MiB before base64. Repair proposals accept up to 65,536 positions and 65,536 triangles within the transport limit. The proposal policy permits up to 1,024 duplicate removals and 4,096 flips. Use trusted local inputs. A reader handles [MCP cancellation notifications](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation) while one worker serializes scene access. Requests wait in an eight-message queue. Send `notifications/cancelled` with the matching requestId for an unwanted render_preview. CPU workers poll between groups of 32 pixels. Pending previews can be skipped. In-flight GPU commands or encoders may finish before the reply is discarded. Cancellation is best effort and a full queue can delay it. Other tools run to completion.

## Verification

Run `target/release/examples/session_bench target/release/axiom` after building the workspace binaries and examples. Use .exe suffixes on Windows. The exchange checks tool results, a rejected edit, and request and response sizes.

Protocol references include the MCP [lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) and [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools). The official TypeScript client benchmark initializes a real child process, checks all 16 schemas, tests cancellation and exercises all tools. The saved workflow includes request sizes, response sizes and elapsed time. Only the local stdio tools subset was tested.

## Hybrid models

Scene summaries include a `conversions` map when the program constructs parametric geometry, indexes a mesh or converts a field. Inspect `bound_scope`, `bound_m`, `tolerance_m` and optional `extraction` per binding. The report describes that conversion in local coordinates. A cached mesh retains its report. Check the revision after a rejected conversion and verify the prior geometry is still available.
