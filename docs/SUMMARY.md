# Documentation Summary

PP Office — a self-hosted, Google-Workspace-style office suite for people and agents. It ships **Sheets** and **Docs** (collaborative text documents with comments, history, agent editing and `.docx`).
Rust core (native and WebAssembly), axum server, SQLite operation log, React + canvas web client.

## Agent Context Guide

Before planning or implementing, read this `docs/SUMMARY.md` file first. Load only the detail docs relevant to the current task, and prioritize `Code Standard` docs for implementation conventions. If docs conflict with code or user intent, use the available question tool before making broad changes.

## Architecture

System design, component interactions, data flows, deployment, and external integrations.

| File | Description |
| ---- | ----------- |
| [sync-and-storage.md](architecture/sync-and-storage.md) | Operations, server ordering, concurrent editing, undo, persistence |
| [text-documents.md](architecture/text-documents.md) | Docs: Yjs documents, ordering and storage, editor, comments, agent edits, Markdown/HTML/`.docx` |
| [xlsx-interchange.md](architecture/xlsx-interchange.md) | What `.xlsx` import/export carries and how |
| [host-integration.md](architecture/host-integration.md) | Auth today, and the proposed contract with a host app such as a drive |
| [thumbnails.md](architecture/thumbnails.md) | Pictures of documents for a host's file list: drawn on the server, when, and what they show |

## Codebase

Directory structure, entry points, API patterns, and key modules.

| File | Description |
| ---- | ----------- |
| [layout.md](codebase/layout.md) | Crates, web client, vendored libraries |
| [http-and-agent-api.md](codebase/http-and-agent-api.md) | HTTP, WebSocket and MCP surface |

## Code Standard

Conventions, naming rules, tech stack versions, and development workflows.

| File | Description |
| ---- | ----------- |
| [conventions.md](code-standard/conventions.md) | Rules that keep replicas equal, how to add features, style |
| [development.md](code-standard/development.md) | Setup, build, test, configuration |
| [deployment.md](code-standard/deployment.md) | Docker, compose, backup and restore |

## Project PDR

Product goals, use cases, business rules, and constraints.

| File | Description |
| ---- | ----------- |
| [product-goals.md](project-pdr/product-goals.md) | Why this exists, principles, decisions |
| [milestones.md](project-pdr/milestones.md) | What is done and what comes next |
| [known-gaps.md](project-pdr/known-gaps.md) | Limits, risks and the Sheets backlog |
