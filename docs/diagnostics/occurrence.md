# occurrence diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## occurrence-bad-uuid

```fluent
{ $text } is not a UUID: it is written as 8-4-4-4-12 hexadecimal digits
```

Args: `text`.

## occurrence-field-out-of-range

```fluent
the { $field } { $value } does not fit its { $bits } bits
```

Args: `bits`, `field`, `value`.

## occurrence-not-v7

```fluent
the id { $text } is not a version 7 UUID: it is version { $version }, variant { $variant }
```

Args: `text`, `variant`, `version`.

## occurrence-traceparent-field

```fluent
the traceparent { $field } { $found } is malformed: { $why }
```

Args: `field`, `found`, `why`.

## occurrence-traceparent-too-short

```fluent
the traceparent is { $length } characters: the shortest is 55
```

Args: `length`.

## occurrence-traceparent-version

```fluent
the traceparent version { $found } is not valid: ff is reserved
```

Args: `found`.

## occurrence-traceparent-zero

```fluent
the traceparent { $field } is all zeros, which is not a valid id
```

Args: `field`.
