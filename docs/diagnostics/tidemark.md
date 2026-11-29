# tidemark diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## tidemark-bad-version

```fluent
the version under the root key { $key } is not a non-negative integer: { $found }
```

Args: `found`, `key`.

## tidemark-no-back

```fluent
no step goes back from version { $from }
```

Args: `from`.

## tidemark-no-loader

```fluent
the form has no loader for version { $version }
```

Args: `version`.

## tidemark-no-version

```fluent
the document has no version under the root key { $key }
```

Args: `key`.

## tidemark-not-a-downgrade

```fluent
a downgrade goes from { $from } to a lower version, not to { $to }
```

Args: `from`, `to`.

## tidemark-registry-back-type-mismatch

```fluent
the back step from version { $from } does not go between the types of its two versions
```

Args: `from`.

## tidemark-registry-back-without-forward

```fluent
the back step from version { $from } has no forward step to undo
```

Args: `from`.

## tidemark-registry-duplicate

```fluent
the { $direction } step from version { $from } is registered twice
```

Args: `direction`, `from`.

## tidemark-registry-gap

```fluent
there is no forward step from version { $from }
```

Args: `from`.

## tidemark-registry-inverted

```fluent
the oldest version { $oldest } is newer than the current version { $current }
```

Args: `current`, `oldest`.

## tidemark-registry-not-current

```fluent
the last forward step, from version { $from }, does not make the registry's current type
```

Args: `from`.

## tidemark-registry-out-of-range

```fluent
the { $direction } step from version { $from } is outside the versions from { $oldest } to { $current }
```

Args: `current`, `direction`, `from`, `oldest`.

## tidemark-registry-type-mismatch

```fluent
the forward step from version { $from } does not make the type the next version takes
```

Args: `from`.

## tidemark-root-not-a-mapping

```fluent
the document's root is not a mapping, so it has no root key to read a version from
```

Args: none.

## tidemark-round-trip

```fluent
stepping version { $version } forward and back did not give the object back
```

Args: `version`.

## tidemark-step-failed

```fluent
the step from version { $from } to { $to } failed: { $cause }
```

Args: `cause`, `from`, `to`.

## tidemark-too-new

```fluent
the document is version { $found }, newer than the { $current } this build reads
```

Args: `current`, `found`.

## tidemark-too-old

```fluent
the document is version { $found }, older than the { $oldest } this build can still migrate
```

Args: `found`, `oldest`.

## tidemark-undecodable

```fluent
the bytes of version { $version } do not decode: { $ext_err_txt }
```

Args: `ext_err_txt`, `version`.

## tidemark-wrong-type

```fluent
the object is not a { $expected }
```

Args: `expected`.
