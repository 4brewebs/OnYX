## ADDED Requirements

### Requirement: Short corrective tool-call errors

The system SHALL answer a tool call with an unknown tool or invalid arguments with a one-line error that names the tool, the offending field and the expected type, or lists the available tools, without executing anything.

#### Scenario: Wrong argument type

- **GIVEN** a tool whose `path` argument is a string
- **WHEN** the model calls it with `path` set to a number
- **THEN** nothing runs and the result is one line naming the tool, `path` and `string`

#### Scenario: Unknown tool

- **GIVEN** a model that calls a tool name not offered in the request
- **WHEN** the call is processed
- **THEN** nothing runs and the result names the unknown tool and lists the available ones
