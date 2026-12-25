# The API for external applications, and the files of the viewer

Reference: Cubism 5.3 (5.3.05). Marks: **[code]** = read in the code, class or
method named; **[data]** = seen in the shipped samples; **[checked]** = classes
of the reference were run headless and the answer or text was compared;
**[derived]** = follows from code that was read, not run; **[unclear]** = open.
Obfuscated class names are given with the end of their package.

`ws` = package `doc/webSocket`, `OW` = `doc/modeling/ui/viewerForOriginalWorkflow`.

How the checks were made: the dispatcher of the API was started headless on a
local port and real WebSocket clients talked to it (two runs, about 850 lines
of protocol). There was no application object and no open project in these runs,
so everything about *content* of documents is [code], the protocol is [checked].
For the viewer, the number helper, the JSON helper, the model3 reader and writer,
the exp3 and pose3 data classes and the class behind the expression panel were
run. The two small classes that write exp3 and pose3 create a file dialog when
they are loaded and could not be run headless; their few conversion steps are
[code], the resulting text is [checked] through their data classes.

---

# Part A. The API for external applications

## A1. Server and settings

[code: `ws/U`, `ws/l`, `ws/x`, `ws/y`, `ws/K`, `ws/N`]

- A plain WebSocket server (`ws://`, no TLS, any path), one JSON text per message.
- Default port **22033**. Allowed 1024 to 65535.
- It does not start with the program. The person switches it on in the dialog
  "External Application Integration Settings".
- The port is probed first. Texts of the failure: "Failed to activate server."
  followed by "The specified port number is already in use." or "Please check the
  port number."; for no number "Please set a valid port number.".
- It listens on all interfaces, but a peer that is not loopback or localhost is
  closed as soon as it opens, unless remote connections are allowed (off by
  default; switching it on asks a question that warns about router and firewall).
  Quirk: the stored setting is only shown; it takes effect when the box is clicked [code].
- Lost connections are found by ping; timeout 100 s.
- Port and remote setting cannot be changed while it runs.
- Stop: all sessions and all stored parameter values are forgotten; clients get
  close code 1001 [checked].

| Setting | Key | Default |
| --- | --- | --- |
| port | `CExternalAppManager.ServerPort` | 22033 |
| earlier ports, tab separated, at most 10 | `CExternalAppSettingDialog.ServerPortList` | 22033 |
| remote connections | `CExternalAppSettingDialog.RemoteConnect` | false |

The dialog has a table: No, Name, Status (Not connected / Connected /
Disconnect), Permission (check box), Token. Its menu can reset the port history,
forget all tokens, and show the API version. The main window has a small light
(off, on, and moving for 4 s after data).

## A2. Envelope

[checked]

| Field | Type | Remark |
| --- | --- | --- |
| `Version` | string | see A4 |
| `Timestamp` | number | ms since 1970 |
| `RequestId` | string | free, echoed |
| `Type` | string | `Request`, `Response`, `Error`, `Event`; case matters |
| `Method` | string | echoed |
| `Data` | object | always needed in a request, also when empty |

Answers have the fields in this order; missing ones are left out. Text form:

    { "Version" : "0.9.0",  "Timestamp" : 1798046062710,  "RequestId" : "r1",  "Type" : "Response",  "Method" : "GetIsApproval",  "Data" : { "Result" : false } }

- `Version` of an answer is the version of the *handler* that answered (0.9.0,
  0.9.1, 0.9.2, 0.9.3 or 1.0.1), not the one asked for. Errors made before a
  handler is chosen, and `GetAPIVersion`, echo the version of the request, or
  leave it out when there was none.
- An error has `Type` `Error` and `Data` `{ "ErrorType" : "..." }`. There is no
  text and no number.
- Requests are read leniently: names and words without quotes are accepted.

### Error types

| ErrorType | When |
| --- | --- |
| `InvalidJson` | not JSON, not an object, `Data` missing, a field of the envelope with a wrong type; also **any unexpected failure inside a handler** |
| `UnsupportedVersion` | version unknown, or the method is newer than the version |
| `MethodNotFound` | method missing or unknown |
| `InvalidType` | `Type` missing, unknown, or not `Request` |
| `InvalidData` | a field of `Data` is missing or has the wrong type |
| `InvalidParameter` | `SetParameterValues` failed while storing |
| `InvalidModel` | no such model, or none is current |
| `InvalidDocument` | the current document is of a kind the method does not know |
| `InvalidView` | exists, never sent [code: no use in the package] |
| `PluginNotRegistered` | not registered, or not permitted |

## A3. What is checked, in order

[code: `ws/l.a(String, WebSocket)`; steps 2 to 11 checked]

1. Message of an unknown connection: ignored.
2. Without permission, a text longer than 3 145 728 characters: the connection
   is closed (1000) without an answer.
3. JSON cannot be read, or is not an object: `InvalidJson` with neither version,
   id nor method.
4. `Data` missing or null: `InvalidJson`.
5. Envelope: `Version` of another type → `InvalidJson`, `""` → `UnsupportedVersion`;
   `Timestamp` neither number nor null → `InvalidJson`; `RequestId` neither string
   nor null → `InvalidJson`; `Type` a number → `InvalidJson`, null, `""` or an
   unknown word → `InvalidType`; `Method` a number → `InvalidJson`, null or `""`
   → `MethodNotFound`.
6. `Data` is not an object: `InvalidJson`.
7. Any method but `RegisterPlugin` on a connection that is not registered:
   `PluginNotRegistered`; the connection stays open.
8. Version unknown: `UnsupportedVersion`.
9. Without permission only `RegisterPlugin` and `GetIsApproval` are answered
   (their `Type` is not looked at then). Everything else, unknown methods too:
   `PluginNotRegistered`.
10. With permission: `Type` must be `Request` (`InvalidType`), the method must
    exist (`MethodNotFound`).
11. An exception in a handler: a bare `InvalidJson`.

After an error of steps 3 to 6, 8 and 11 the connection is **closed** (1000) if
it is not registered yet. A registered connection stays open.

All messages of all clients are handled one after another on one thread, so
answers come in the order of the requests. The one exception is the late answer
of `RegisterPlugin`.

## A4. Versions

[code: `ws/j`; checked]

Known: 0.9.0, 0.9.1, 0.9.2, 0.9.3, 1.0.0, 1.0.1 (newest).

- Which one counts: `Version` of the message, else the one set with
  `SetGlobalVersion` for this connection, else the newest.
- A version is 1 to 3 whole numbers with dots. Missing places count as 99:
  "1" is 1.99.99, "1.0" is 1.0.99. The greatest known version that is not above
  it is used. "0.9.5" acts as 0.9.3, "9.9.9" as 1.0.1.
- Below 0.9.0, four places, or anything else: `UnsupportedVersion`.

## A5. Registration, token, permission

[code: `ws/l`, `ws/K`; checked except where marked]

`RegisterPlugin`, `Data`:

| Field | Type | Remark |
| --- | --- | --- |
| `Name` | string, needed | may be empty |
| `Icon` | string or null | picture as data URL |
| `Path` | string or null | stored, not used [code] |
| `Token` | string or null | from an earlier registration |

A wrong type gives `InvalidData` and closes the connection.

Icon: a text longer than 393 216 characters is `InvalidData` (393 216 passes,
393 217 does not). A text that does not start like `data:x/y;base64,` is
accepted and gives no icon. Otherwise it must be a square picture of 32 to 256
pixels (32 and 256 pass; 16, 31, 257, 64×32, bad base64 and something that is no
picture fail). A failure closes the connection.

Answer: `{"Token":"<32 hex digits>"}`, version 0.9.0.

- The token sent is known, was permitted, and the `Origin` header of the
  handshake is the same as then (both missing counts as the same): the same
  token comes back **at once** and the connection is permitted at once.
- Otherwise a new random token, and the answer comes after **500 ms**. The
  connection only counts as registered then; requests in between get
  `PluginNotRegistered`. A token that was never permitted is replaced too.
- Registering again on the same connection starts it afresh: subscriptions are
  lost (the version set for it as well [code]).

Permission: the person ticks the box in the dialog. **The client is not told.**
It asks with `GetIsApproval` → `{ "Result" : true }` or `false`.

- Several connections can use one token, and share its permission.
- Taking it away works for all of them: requests get `PluginNotRegistered`. But
  **events they had subscribed to are still sent**.
- "Disconnect" in the dialog closes the connection and forgets the session [code].

Store: `settings/ExternalApp_user.xml` in the folder for user data; per token the
time of last use, a mark "never permitted yet", whether it is permitted now, and
the origin. Written 3 s after a change. Entries that were never permitted, or not
used for 30 days, are dropped when it is read or written; one whose permission was
taken away stays until then [code: `ws/CExternalAppAuthManager`]. Quirk: permission
given to a connection that never registered is stored under the empty token (seen in
the file of the second run). This opens nothing but the size limit of A3 step 2 for
other unregistered connections of that origin, since step 7 comes first [derived].

## A6. Methods

"From" is the lowest version; below it: `UnsupportedVersion`. The next column
is the version written in the answer; with two, the higher one is used when the
request has at least that version.

| Method | From | Answer version |
| --- | --- | --- |
| `RegisterPlugin`, `GetIsApproval` | 0.9.0 | 0.9.0 |
| `GetAPIVersion` | 0.9.1 | that of the request |
| `SetGlobalVersion` | 0.9.1 | 0.9.1 |
| `GetCurrentEditMode` | 0.9.0 | 0.9.0 |
| `GetCurrentModelUID` | 0.9.0 | 0.9.0, 0.9.1 |
| `GetCurrentDocumentUID`, `GetDocument` | 0.9.3 | 0.9.3 |
| `GetDocuments` | 0.9.0 | 0.9.0, 0.9.1 |
| `GetParameters` | 0.9.0 | 0.9.0, 0.9.1, 1.0.1 |
| `GetParameterGroups`, `GetParameterValues`, `SetParameterValues` | 0.9.0 | 0.9.0, 0.9.1 |
| `ClearParameterValues` | 0.9.1 | 0.9.1 |
| `GetPhysicsInfo`, `SetPhysicsInfo` | 0.9.2 | 0.9.2 |
| `SendCubismLog` | 0.9.3 | 0.9.3 |
| `NotifyChangeEditMode`, `NotifyPhysicsFileExported`, `NotifyMotionFileExported`, `NotifyMotionSyncFileExported` | 0.9.0 | 0.9.0 |
| `NotifyMocFileExported` | 0.9.0 | 0.9.0, 0.9.3 |

UIDs of documents, model instances, tracks and parameter groups are random (32
hex digits), made with the object. They are not the same in the next run. Most
calls only look at the **current** document.

### Version

- `GetAPIVersion` → `{"Version" : "1.0.1"}` [checked].
- `SetGlobalVersion`: `Version` string, or null/missing to reset. It must be
  exactly one of the known names, else `UnsupportedVersion`; not a string:
  `InvalidData`; answer `{}` [checked]. Quirk: the word `unknown` is accepted,
  after which every request without a version fails [checked].

### State

- `GetCurrentEditMode` → `{ "EditMode" : x }` [code]:

  | x | |
  | --- | --- |
  | `Modeling` | |
  | `ModelingMeshEdit` | mesh editor |
  | `Physics` | physics window open while modeling |
  | `Animation` | |
  | `FormAnimation` | the current view is a form animation |
  | `""` | anything else |

- `GetCurrentModelUID` → `{ "ModelUID" : uid }` [code]. Modeling: the instance
  shown in the current view. Physics window: its own instance. Animation, from
  0.9.1: the selected track, if it is a model or a moc3. Nothing fits, mesh
  editor, or animation with 0.9.0: `InvalidModel`.
- `GetCurrentDocumentUID` → `{ "DocumentUID" : uid }` [code]. No document open:
  **no answer at all**. Another kind of document: `InvalidDocument`.

### Documents

`GetDocuments` → [code, text of the builder checked]

    PhysicsDocuments:   [ { DocumentUID, DocumentFilePath, ModelUID } ]
    ModelingDocuments:  [ { DocumentUID, DocumentFilePath, Views: [ { ModelUID } ] } ]
    AnimationDocuments: [ { DocumentUID, DocumentFilePath, Views: [ { ModelUID, ModelFilePath } ] } ]

- `AnimationDocuments` from 0.9.1. The lists are always there, also empty.
- The path is `""` while a document has not been saved.
- `PhysicsDocuments` has at most one entry: the open physics window. It carries
  the document UID of the project it belongs to.
- "Views" of an animation are its model and moc3 tracks, not groups.
- A failure is `InvalidDocument` here.

`GetDocument`: `DocumentUID` string (else `InvalidData`). Same lists without
`DocumentUID`, only those that apply. An unknown UID gives **`{}`, no error**
[checked].

### Parameters

`GetParameters`, `GetParameterGroups`: `ModelUID` and/or `DocumentUID`, each a
string or null (else `InvalidData`). It is enough if one of them fits the current
document or instance (from 0.9.1 also the selected track). None fits:
`InvalidModel`. If the document UID fits a document with several instances, one
answer per instance is sent, all with the same request id [code].

`GetParameters` → `{ "Parameters" : [ ... ] }`, in the order of the palette,
depth first:

| Field | |
| --- | --- |
| `Id`, `Name` | |
| `GroupUID` | group it is in |
| `Default`, `Max`, `Min` | numbers as Java writes floats: `-30.0`, `1.0E-4` |
| `Repeat` | bool |
| `Type` | 0 normal, 1 blend shape |
| `Keyform` (from 1.0.1) | `[ { "Value" : x } ]`, the different key values of all objects, ascending |

Key values: normal parameters from key bindings, blend shape parameters from
blend shape keys; a model track takes both, a moc3 track those the Core reports.

`GetParameterGroups` → `{ "Groups" : [ { "GroupUID", "GroupName" } ] }`. The set
of groups is sorted by palette order. The root group is a member of that set
[data: three projects] and is not found in the palette list, so it sorts to the
front: **the first entry is the root**, named `Root Parameter Group` [derived].

`GetParameterValues`: `ModelUID` string (else `InvalidData`), `Ids` null or a list
of strings (else `InvalidData`, checked). → `{ "Parameters" : [ { "Id", "Value" } ] }`.

- Without `Ids`, or with an empty list: all, in palette order.
- Unknown ids are left out. If the *last* one asked for is unknown, a comma is
  left over and the answer is not valid JSON [derived].
- Animation (from 0.9.1): values of the curves at the current frame, 0 for a
  parameter without a curve, in no fixed order [code].
- Unknown UID: `InvalidModel`.

`SetParameterValues`: `ModelUID` string, `Parameters` list of `{ "Id" : string,
"Value" : number }`. Checks in this order: the UID is a string (`InvalidData`,
checked), the model is shown in an open view (`InvalidModel`), the list
(`InvalidData`), storing (`InvalidParameter`). Answer `{}`. Unknown ids are
accepted silently [code].

The values are kept per model and used at the next drawing [code]:

- Modeling view: parameters are set once, then the store is emptied. The view
  keeps drawing until 500 ms after the last message.
- Physics window: the values lie over the parameters in every frame until 500 ms
  after the last message.
- Animation: they feed the record buttons of the timeline, which write keys at
  the current frame of the selected track.
- Nothing is applied while a file is being opened.

`ClearParameterValues`: `ModelUID` string (else `InvalidData`). Answer `{}`, for
unknown models too [checked].

### Physics

Only while the physics window is open. Otherwise there is **no answer** [checked].
`ModelUID` string (else `InvalidData`), another model: `InvalidModel`.

- `GetPhysicsInfo` → `{ "Fps" : n }`; **no answer** if the project has no rate.
- `SetPhysicsInfo`: `Fps` null removes the rate (the window then shows 60); a
  number must be 10 to 120, else `InvalidData`; answer `{}`
  [code: `ViewerUI_Main`].

### Log

`SendCubismLog` [checked]: `Message` string of at most 5000 characters, `Type`
null, `info` or `warning` (other words act as info), `Display` bool or null
(default true). Answer `{}`. 5001 characters: `InvalidData`.

## A7. Events

Subscribe with the method of the same name and `{ "Enabled" : true }`, end with
`false`. Not a bool: `InvalidData`. The answer is always `{ "Accepted" : true }`.
It counts for this connection only.

An event has `Type` `Event`, no `RequestId`, and the version of the handler that
took the subscription.

| Event | `Data` | Sent |
| --- | --- | --- |
| `NotifyChangeEditMode` | `EditMode` | on every change, and when the physics window opens or closes |
| `NotifyMocFileExported` | `Path`, `ModelFilePath`, from 0.9.3 `Files` | after the export of a moc3 |
| `NotifyPhysicsFileExported` | `Path`, `ModelFilePath` | after the *separate* export of physics; not for the one that comes with a moc3 |
| `NotifyMotionFileExported` | `Path`, `ModelFilePath` | per motion file; `ModelFilePath` is the animation project |
| `NotifyMotionSyncFileExported` | `Path`, `ModelFilePath` | after the export of motion sync |

- `ModelFilePath` is the project, `""` when it was never saved.
- `Files` has absolute paths in the order of writing: moc3, textures, physics3,
  userdata3, cdi3, motionsync3, model3. For an export as zip: `export.zip`,
  `preview.zip`, `original.zip`, and `Path` is the folder [code].
- If the person cancels the file dialog of a single motion, the event is still
  sent, with `Path` `""` [derived].

Physics and moc3 events were seen in the runs by calling the sender directly;
the moments of sending are [code].

## A8. For a program without a window

Suggestions, not reference behaviour.

- Start only by an explicit command, listen on the loopback address only. The
  reference listens everywhere and closes strangers afterwards.
- Permission: there is nobody to tick a box. Use a list of permitted tokens (a
  file or an option) that a separate command edits. Answer `RegisterPlugin` as the
  reference does, with a token that is not permitted; `GetIsApproval` says `false`
  until the list has it. A switch that permits all local clients is handy for
  tests; it should be off by default, because any web page can open a WebSocket to
  localhost. For the same reason keep the check of `Origin`.
- Keep the order of checks (A3), the closing, and the version of the handler in
  answers. Clients may depend on them.
- Always answer. Where the reference is silent, use `InvalidDocument` (no document
  for `GetCurrentDocumentUID`) and `InvalidModel` (no physics).
- Always write valid JSON (`GetParameterValues` with unknown ids).
- Stop events when the permission is taken away.
- `GetCurrentEditMode`: `Modeling` for an open cmo3, `Animation` for a can3, `""`
  otherwise. The other modes are windows.
- `SetParameterValues`: keep the values per model and use them for the next
  picture. The 500 ms rules only concern redrawing.
- The 500 ms wait before a new token is not needed by clients.

## A9. What this project does

`l2d serve PROJECT...` (`crates/cli/src/serve.rs`), one thread for all messages.

- It listens on the loopback address, `--remote` opens it to other computers.
- Permission is in a file (`l2d allow NAME` changes it, also while the server
  runs). Programs keep their token and permission; a token only counts together
  with the `Origin` it was given to.
- Documents are the files of the command line, the first one is the current one. A
  project that changes on the disk is read again; the UIDs stay.
- An animation shows the first frame of the work area of its first scene.
- Values that programs set are kept until they are cleared; `--picture` draws the
  first model with them whenever they change.
- `GetPhysicsInfo` answers without the physics window; without a rate the answer
  is `{}`. A rate that is set lasts as long as the server.
- Events can be subscribed to but are never sent: exports are other commands.
- Requests have to be proper JSON; the picture of a program is not looked at,
  only its size. `RegisterPlugin` answers at once.

---

# Part B. The files of the viewer

The viewer is not a separate jar. The start script of the viewer runs another
main class (`OW/OWViewerDropFrame`) of the editor's jar.

Who writes what [code]:

| File | Editor | Viewer |
| --- | --- | --- |
| `model3.json` | new, with the files of the export | changes and completes it |
| `exp3.json`, `pose3.json` | no | yes |
| `userdata3.json` | yes | only shows it |
| `physics3`, `cdi3`, `motionsync3`, `motion3` | yes | only reads them |

## B1. Text and numbers

[checked]

- JSON with tabs, `"Key": value`, line feed only, no newline at the end, UTF-8,
  letters outside ASCII written as they are. Missing values are left out.
  **Empty lists are written** as `[]` (in model3, exp3 and pose3).
- Numbers of exp3, pose3 and the fade times of model3 that the viewer sets are
  32-bit floats rounded to **3 decimals, half to even on the exact binary value**,
  without trailing zeros or exponent: 0.5 → `0.5`, 30 → `30`, 0.0625 → `0.062`,
  0.0005 → `0.001`, 0.0025 → `0.002`, 0.00001 → `0`, −0.0001 → `0`, 12.34567 →
  `12.346`.
- The rounding uses the number format of the system language. With a decimal
  comma it fails with an exception. We should always use a point.

Reading and writing the twelve shipped model3 files with the reference's own
classes gives the same bytes for seven. The other five differ for known reasons,
which a script predicts for each file: three have a newline at the end, two have
the keys in an older order.

## B2. model3.json

### All sections, in the order they are written

[code: `exporter/cQ`; checked]

    Version                 3
    FileReferences
      Moc                   path
      Textures              [ path ]
      Physics               path
      UserData              path
      Pose                  path
      DisplayInfo           path (cdi3)
      MotionSync            path (motionsync3)
      TrackCursorInfo       path (ctc3)
      Expressions           [ { Name, File } ]
      Motions               { group: [ { File, Sound, MotionSync, FadeInTime, FadeOutTime } ] }
    Groups                  [ { Target, Name, Ids } ]
    HitAreas                [ { Id, Name } ]

- Paths are relative to the folder of the file, with `/`.
- `Groups`: `Target` is `Parameter`, `Name` is `EyeBlink` or `LipSync`.
- Older files have `UserData` after `Pose` or at the end, and `FadeInTime`,
  `FadeOutTime` before `Sound` [data: Haru, Hiyori].
- **`Layout` is not known to the writer.** The runtime reads it (`CenterX`,
  `CenterY`, `X`, `Y`, `Width`, `Height`), but the viewer drops it when it saves,
  like every other key it does not know [checked]. No sample has one [data]. We
  should keep unknown keys.

### What the editor writes

`Moc`, `Textures`, `Physics`, `UserData`, `DisplayInfo`, `MotionSync` and
`Groups`, as far as they exist; never `Pose`, `TrackCursorInfo`, `Expressions`,
`Motions` or `HitAreas`. `EyeBlink` comes before `LipSync`.

### What the viewer changes when it saves

[code: `OW/data/OWData_Project.saveModel3Json_exe`]

| Section | Rule |
| --- | --- |
| `Expressions` | from its list; left out when empty |
| `Motions` | from its list; left out when there is no motion at all. Otherwise all groups are written, an empty one as `[]` |
| `Pose`, `UserData` | from its entry; left out when there is none |
| `HitAreas` | made new from the model (B6); always written, `[]` when there are none |
| `Version`, `Moc`, `Textures`, `Physics`, `DisplayInfo`, `MotionSync`, `TrackCursorInfo`, `Groups` | as they were read |

Consequences:

- An expression, motion, pose or user data file that could not be loaded is not
  in the lists, so **its entry disappears** at the next save. The person only sees
  a list of the files at loading.
- Hit areas whose id does not start with `HitArea` disappear as well.
- A fade time read from the file and not touched goes through the same rounding.
- Saving into another folder does not change the paths, so they point nowhere.
- The suggested name is the old name up to its **first** point.
- Before saving, changed expressions and poses are offered for saving. On "no" the
  model3 may name files that do not exist.

### Reading

[checked]

| Content | Result |
| --- | --- |
| no JSON | refused |
| `Version` missing | refused |
| `Version` not 3 | refused (`"3"` as text passes) |
| `null` in `Textures`, `Expressions`, in a motion group, or as a group | refused |
| only `Version` | read |

If a moc3 is opened instead, the viewer looks in its folder for a model3 with the
same name, upper and lower case being equal; without one it asks for the model3.
A model3 is **not** made from a moc3 [code: `OWViewerDropFrame.openMoc`].

There is a command that joins two model3 files: the new export gives moc,
textures, physics and `Groups`; the old file keeps the rest and is overwritten.
The old moc, textures and physics files are deleted first [code: `OW/aS.b`].

## B3. Adding files

[code: `OW/aN.a(File, boolean)`, `OW/aS`, `OW/aT`]

Files or folders are dropped on the window; folders are searched through, in the
order the system lists them. The ending decides, in any case:

| Ending | What happens |
| --- | --- |
| `.motion3.json` | a motion in the group `""` |
| `.exp3.json` | an expression |
| `.pose3.json` | the pose, replacing the present one without a question |
| `.userdata3.json` | the user data, replacing the present one |
| other | ignored, with a line in the log |

So physics, cdi3 and motionsync3 cannot be added here.

- Nothing is searched for by itself: opening a model3 only loads what it names.
- The path is relative to the model's folder and may start with `../`. Only a file
  on another drive has none. Then the viewer offers to copy it (over an existing
  one): motions to `motions/`, expressions to `expressions/`, a pose next to the
  model3; other files are left out.
- Paths with letters outside ASCII cause a warning, nothing more.
- Versions: exp3 and pose3 without `Version` count as 3. With another version the
  answer depends on the way in [code: `OW/aN`, `OW/application/m`, `OW/b/m`]:
  - added by the person: a question that names the file and its version ("The
    specified file is a newer version that this editor does not support. It may not
    load correctly. … Would you like to continue loading?"). OK loads it, cancel drops
    it without a further message. An older version gets the same text;
  - named in the model3, or a motion taken as an expression: refused, with a line in
    the log;
  - loaded again: accepted, with a line in the log.
  User data must have version 3.

## B4. Motions

[code: `OW/application/motion/*`, `OW/setting/motion/*`]

- A new motion goes to the group with the **empty name**, which is made when
  needed. The same file can be added more than once. No fade time is written.
- The group is a free text; the panel has a button for `Idle` and one that clears
  it. A first letter in lower case only gives a hint. Names seen: `Idle`,
  `TapBody`, `Tap`, `Flick`, `FlickUp`, `FlickDown`, `Tap@Body`, `Flick@Body`,
  `""` [data].
- Moving a motion puts it at the end of the other group. A group without motions
  is removed when a motion is moved or deleted; a new group goes to the end.
- Renaming a group to a name that exists joins them: motions of the existing group
  first, then those of the renamed one, at the place of the existing group.
- `Idle` is the group the viewer plays by itself.
- `FadeInTime`, `FadeOutTime`: only when the person sets them; seconds, from whole
  milliseconds. The boxes start at 1000 ms, range 0 to 10000. They replace the
  times in the motion3 file; without them those count.
- `Sound`: relative path. The dialog offers mp3 and wav. The path is only taken if
  the file exists; an empty text removes it.
- `MotionSync`: the **name** of a setting in the motionsync3 file, not its id. No
  sample has one [data].
- A command sets fade times of many motions at once: all, or those with a given
  value, or those without one; fade in, fade out or both; to a value or to none.
  The same exists for expressions.

## B5. exp3.json

[code: `OW/application/expression/*`, `OW/b/d`, `OW/infrastructure/a/a/*`]

Order, checked:

    Version       3
    Type          "Live2D Expression"
    FadeInTime    seconds, only if set
    FadeOutTime   seconds, only if set
    Parameters    [ { Id, Value, Blend } ]

The 37 shipped files come from an older viewer: they have no `Version`, and are
otherwise the same. 18 have fade times (all 0.5 and 0.5), 19 have none. `Multiply`
is used 26 times (Haru, Mao), `Overwrite` never, all else is `Add` [data].

### Making a new one

- The name offered is `expression1`, `expression2`, … : the first number for which
  neither the file nor the expression name is taken. File `NAME.exp3.json` **next to
  the model3** (not in `expressions/`).
- File name: not blank, only letters, digits, `_`, space and
  ``( ) { } [ ] + - = ' ` ^ , . ; ~ ! # $ % & @``.
- Expression name: not blank, not used. For an added file it is the file name
  without `.exp3.json`; a setting (off by default) keeps the ending.
- The same file cannot be listed twice.
- It starts **empty**: no parameters, no fade times. The file is only written when
  the person saves.

It is not a snapshot of the current parameter values. Each parameter is ticked
and set by itself:

- Ticked: added at the end with `Add` and value 0, that is, the target is the
  parameter's default.
- The slider sets the *target*, the value the parameter should reach from its
  default. What is stored:

  | `Blend` | Stored value | Target shown |
  | --- | --- | --- |
  | `Add` | target − default | value + default |
  | `Multiply` | target / default; the target itself if the default is 0 | value · default; the value itself if the default is 0 |
  | `Overwrite` | target | value |

- Changing the blend mode keeps the target and calculates the value again.
- Taking a parameter out and in again restores its value, at the end of the list.
- The menu only offers `Add` and `Multiply`. `Overwrite` is kept from a file but
  cannot be chosen.

Checked with the reference's class:

| Step | Stored |
| --- | --- |
| default 0, ticked | Add 0 |
| target 0.3 | Add 0.3 |
| default 1, Add, target 0.3 | Add −0.7 |
| the same to Multiply | Multiply 0.3 |
| then target 0.5, back to Add | Add −0.5 |
| default 0, Multiply, target 12 | Multiply 12 |
| default 0.8, Multiply, target 1 | Multiply 1.25 |

Note: `Multiply` with a default of 0 has no effect in the runtime as long as the
parameter is 0, although the panel shows the target.

### Fade times

Missing means 1 s in the runtime. Kept as whole milliseconds, so 0.25 is 250. The
boxes are off for a new expression and start at 1000 ms, range 0 to 10000. Taking
the tick away removes the key.

### Loading and saving

- Reading is lenient [checked]: an unknown, lower case or missing word in `Blend` is
  `Add` (and is written as `Add`), a missing `Value` is 0, a missing `Id` becomes the
  id `NullValue`, an id given twice stays twice, `Type` is not looked at, `{}` is an
  empty expression, a negative fade time is kept. Refused: no JSON, something that is
  no object, `Version` 2 or 4 (see B3).
- Parameters the model does not have are dropped when saving [checked].
- The order of `Parameters` is that of the file, not that of the model.
- "Save all" writes every expression to one chosen folder and changes the paths in
  the model3; `.exp3.json` is added when it is missing.

### Expressions from motions

[code: `OW/a`, `OW/aN.b(File, List)`] A motion3 file can be taken as an
expression: every parameter with keys gets its value of **frame 0** as target, with
`Add`. The file is `expressions/NAME.exp3.json`. If that expression name or file is
already listed, the motion is refused.

This is the way to make an expression from parameter values. For us: one command
that takes a list of values (or a pose of the model), stores target − default with
`Add`, and leaves out parameters at their default unless asked.

## B6. Hit areas

[code: `OW/data/model/modelSdk/OWData_ModelSDK.createArtMeshEntity`]

- Every mesh whose **id starts with `HitArea`** (case matters) is a hit area. There
  is no other way to make one, and none can be added or removed by hand. The panel
  says the same.
- `Id` is the id of the mesh. `Name` is typed by the person; `""` until then. Names
  of the old model3 are kept by id. The panel recommends letters and digits with a
  capital first.
- Order: the tree of parts, depth first; in a part first its child parts, then its
  meshes by their number in the moc3.

Checked with a script on the twelve shipped pairs of moc3 and model3: ids and
order agree in all of them (two have none and `[]`). In these samples the order by
mesh number would give the same. Names in the samples: `Head`, `Body` [data]; they
do not follow from the id (`HitArea` is `Head` in one model and `Body` in others),
so a program should ask for them, or suggest what follows the prefix.

In the viewer the area is the bounding box of the mesh.

## B7. pose3.json

[code: `OW/application/OWPoseEditableEntry`, `OW/b/c/*`, `OW/infrastructure/a/b/*`]

Order, checked:

    Version       3
    Type          "Live2D Pose"
    FadeInTime    seconds, only if set
    Groups        [ [ { Id, Link: [ id ] } ] ]

`Link` is always written, also empty. The five shipped files have no `Version`, all
links are empty, and two have a fade time (0.5 and 0.2) [data].

- A new pose is named after the model3, `NAME.pose3.json`, next to it. It has no
  groups. A present one is replaced after a question.
- The panel is a table with one row per part of the model: part id, group number,
  parent id. The group number is any whole number; anything else means "in no
  group". The parent is typed; it makes the part a link of that parent.
- Writing: groups in ascending order of their numbers; the numbers themselves are
  not stored, and are 0, 1, 2, … after loading. **Inside a group the order is that of
  the parts in the model**, not that of the file that was read.
- This matters: at the start the runtime shows the first part of every group. Saving
  in the viewer can change which one that is [derived].
- `Link` of a part: all rows that name it as parent, in the order of the model.
- Lost on saving: parts the model does not have, and links of a parent that is in
  no group. A part has one parent and one group; of several the last counts.
- A link to a part that the model does not have breaks loading: the row is looked
  up without a check [derived].
- Fade: missing means 0.5 s, negative too (runtime). The panel shows 500 ms, range
  0 to 10000. Once it is touched the key is written; it cannot be removed again.
  Fade out does not exist.

We should keep the order of the file and refuse unknown parts with a message.

## B8. userdata3.json

[code: `exporter/CUserDataJsonParser`; data] Written by the editor only.

    Version       3
    Meta          { UserDataCount, TotalUserDataSize }
    UserData      [ { Target: "ArtMesh", Id, Value } ]

- One entry for each mesh whose user data is not empty, in the order of the model's
  list of meshes. The value is written as it is, with its line breaks.
- `TotalUserDataSize` is the sum of the lengths of the values in **UTF-8 bytes**.
- No entry: no file, and no key in the model3.

The three shipped files (Haru 3 entries, 9 bytes; Hiyori 7, 35; Mark 5, 20) agree
with both counts by script. The four sample *projects* have none.

The viewer shows the table and cannot change it. The runtime uses only entries with
target `ArtMesh`.

## B9. What this project does

`l2d edit MODEL.model3.json …` (`crates/edit/src/runtime.rs`), with the
operations of `l2d operations runtime`.

- Unknown keys of `model3.json`, `exp3.json` and motions stay, and so do entries
  whose files are missing.
- Expressions are made from the values that parameters shall reach, and go to
  `expressions/`. `Multiply` for a parameter with the default 0 is refused, since
  it has no effect in players.
- The order inside of a group of a pose is the one that is asked for, because the
  first part is the one that is shown.
- Files from other folders are copied into the folder of the model.

---

## Open

- Contents of documents over the API were read, not run: there was no application
  behind the dispatcher. Most in doubt: several answers to one `GetParameters`, the
  order of values in an animation.
- The left-over comma in `GetParameterValues` and the event after a cancelled motion
  export are derived.
- `GetParameterGroups` with the root first is derived from the sorting and the sample
  projects.
- The writer classes for exp3 and pose3 were not run themselves (see the top).
- No sample has `Layout`, `MotionSync`, `TrackCursorInfo`, `Overwrite`, a filled
  `Link`, or a hit area inside a nested part whose order would tell the two orders
  apart.
