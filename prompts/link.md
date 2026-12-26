Several papers about the same loan files were read one at a time, so one person may appear under several spellings or as a role ("father of Kamal", "Rafiq"). You get the desk's own names and a list of facts already taken from the papers.

Return one JSON object:
{"names": {"<name as written in a fact>": "<the one name to use>"}, "retractions": {"<id of a retraction fact>": ["<doc_id of the earlier paper it takes back>"]}}

- "names": include every name that should change. Use the desk's own spelling (borrower, people, starting record) when it is the same person, otherwise the fullest English spelling. Names that are already right may be left out.
- Join two names only when they are clearly one person: the same name in another script or spelling, a short form used about the same family and plot, or a role that only one person fits. The same full name is the same person unless a paper shows otherwise. Two people with different fathers are different. If unsure, do not join them.
- "retractions": for each fact of kind "retraction", the earlier papers by the same speaker whose statement is taken back.
Do not add, remove or judge any fact.
