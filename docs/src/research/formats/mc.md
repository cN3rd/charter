---
type: Format
title: .mc
description: Malody's JSON chart format, profiled from Quaver.API test fixtures.
resource: https://raw.githubusercontent.com/Quaver/Quaver.API/master/Quaver.API.Tests/Malody/Resources/1574436578.mc
tags: [format, malody]
status: draft
---

# .mc

Malody's JSON chart format, profiled from `Quaver.API` converter fixtures. For current adapter
availability see [Ruleset plugins](../../rulesets.md).

## Structure

The top-level JSON object contains a `meta` object and `time`, `effect` and `note` arrays.
Notes specify `beat`, an optional `endbeat`, and `column`.

Quaver converts `.mc` to `.qua` and maintains tests covering scroll-velocity `effect` conversion.
The surveyed sources establish this file structure but do not document current Malody editor
workflows.
