# tidemark-files diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## tidemark-files-aliased-anchor

```fluent
the { $format } node at { $path } is the anchor &{ $anchor }, which an alias repeats: an edit there would change every alias too, so it is refused
```

Args: `anchor`, `format`, `path`.

## tidemark-files-backup

```fluent
the backup { $path } could not be made: { $ext_err_txt }
```

Args: `ext_err_txt`, `path`.

## tidemark-files-backup-exists

```fluent
the backup { $path } is already there: it is never overwritten
```

Args: `path`.

## tidemark-files-changed-since-read

```fluent
{ $path } changed after it was read: nothing was written
```

Args: `path`.

## tidemark-files-document

```fluent
the { $format } document: { $cause }
```

Args: `cause`, `format`.

## tidemark-files-duplicate-key

```fluent
an object has the key { $key } twice in one mapping
```

Args: `key`.

## tidemark-files-encode

```fluent
an object does not serialize: { $ext_err_txt }
```

Args: `ext_err_txt`.

## tidemark-files-exists

```fluent
{ $path } is already there: a create never replaces a file
```

Args: `path`.

## tidemark-files-input

```fluent
the input could not be read: { $ext_err_txt }
```

Args: `ext_err_txt`.

## tidemark-files-key-not-scalar

```fluent
an object's mapping key is a { $found }: a document's keys are text
```

Args: `found`.

## tidemark-files-migrate

```fluent
{ $path } does not migrate: { $cause }
```

Args: `cause`, `path`.

## tidemark-files-needs-file

```fluent
the schema version is kept in { $key }, a file beside the document, and the document is a stream with no file
```

Args: `key`.

## tidemark-files-no-such-path

```fluent
the edit { $edit } names { $path }, which the document does not hold
```

Args: `edit`, `path`.

## tidemark-files-not-round-trip

```fluent
the object written as { $format } would not read back as it is
```

Args: `format`.

## tidemark-files-not-utf8

```fluent
the input is not UTF-8 text: { $ext_err_txt }
```

Args: `ext_err_txt`.

## tidemark-files-output

```fluent
the output could not be written: { $ext_err_txt }
```

Args: `ext_err_txt`.

## tidemark-files-parse

```fluent
the { $format } text does not parse: { $ext_err_txt }
```

Args: `ext_err_txt`, `format`.

## tidemark-files-path-taken

```fluent
the edit { $edit } puts a key at { $path }, which the document already holds
```

Args: `edit`, `path`.

## tidemark-files-read

```fluent
{ $path } could not be read: { $ext_err_txt }
```

Args: `ext_err_txt`, `path`.

## tidemark-files-stamp-mismatch

```fluent
the object written as { $format } would read as version { $found }, not the current { $current }: its type must carry its version
```

Args: `current`, `format`, `found`.

## tidemark-files-unsupported

```fluent
the { $format } form cannot { $edit } at { $path }
```

Args: `edit`, `format`, `path`.

## tidemark-files-write

```fluent
{ $path } could not be written: { $ext_err_txt }
```

Args: `ext_err_txt`, `path`.
