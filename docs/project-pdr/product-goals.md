# Product goals

## Problem

The company's drive (PP Hub) uses an OnlyOffice container for editing, which has led to locked files, lost file data, and difficulty for agents to work with documents.

## Goal

A self-hosted suite that is convenient and complete in the way Google Docs/Sheets are. **Fidelity with Microsoft Office is not the goal.** It should be usable as a self-hosted product, as something a host application embeds, and, later, as a library. Written in Rust for performance.

## Principles

- The native document is the source of truth; Office files are import/export.
- No file locks. Live editing by several people.
- Agents are first-class users, through the same operations as people.
- Never acknowledge an edit that is not on disk.
- Accounts, sharing and file organisation belong to the host application.

## Use cases

- Staff edit shared tracking sheets together (for example, booking and campaign reports with dropdowns, comments and images).
- Bring existing `.xlsx` files in, and hand `.xlsx` files out.
- Agents read and update sheets over HTTP or MCP while people work in them.
- Staff write documents together with comments; `.docx` files come in and go out.
- Agents draft, edit and comment on documents while people work in them.
- A drive application lists, opens and manages documents.

## Decisions

| Decision | Reason |
| -------- | ------ |
| Operation log with server ordering, not file saving | removes locks and whole-file overwrites |
| One Rust core for server and browser | replicas behave identically |
| IronCalc as formula engine | Rust, compiles to WebAssembly; avoids writing an engine |
| Canvas grid | cost depends on what is visible, not sheet size |
| Sheets before Docs | order chosen when work started |
| Text documents are Yjs documents: Yrs on the server, Yjs in the browser | Rust has no ProseMirror to apply edits with; Yjs gives merging, offline edits and editor bindings. Replicas stay equal through the shared binary format, not one Rust core |
| Docs pageless | print-accurate pagination costs far more than it is worth today |
