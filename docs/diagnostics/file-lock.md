# file-lock diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## file-lock-io

```fluent
{ $path }: { $ext_err_txt }
```

Args: `ext_err_txt`, `path`.

## file-lock-not-regular

```fluent
the lock { $path } is not a regular file, so it cannot be locked
```

Args: `path`.

## file-lock-relative-path

```fluent
{ $path } is a relative path; a lock is only ever taken at an absolute one
```

Args: `path`.

## file-lock-replaced

```fluent
the lock { $path } was replaced { $attempts } times while being taken: try again
```

Args: `attempts`, `path`.

## file-lock-timeout

```fluent
the lock { $path } is still held after { $waited_ms }ms: another process holds it; try again once it exits
```

Args: `path`, `waited_ms`.
