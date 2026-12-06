# Tasks

Open and finished work items for margen, one Markdown file per task.

## Files

- Name: `NNNN-short-slug.md`. Ids are zero-padded, sequential and never reused.
- Frontmatter (YAML):

  ```yaml
  ---
  id: 1
  title: Short imperative title
  status: open        # open | in-progress | blocked | done | dropped
  area: rsp-layout
  created: 2026-12-06
  related:
    - docs/rsp.md
  ---
  ```

- Body sections: **Goal**, **Context**, **Constraints** (link the relevant guidelines), **Open questions**, **Done when**. Leave out a section that has nothing in it.

## Working on a task

- Read the task file before starting, and the docs it links.
- Update `status` as work starts, stalls or finishes. Add short dated notes under a **Notes** section for decisions or findings that later work needs.
- Finished or abandoned tasks keep their file, with status `done` or `dropped`.
