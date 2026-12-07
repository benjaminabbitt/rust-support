# local-instance diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## local-instance-bad-name

```fluent
{ $name } is not a plain file name: a file of the instance is named in its directory, never by a path
```

Args: `name`.

## local-instance-failed

```fluent
the instance lock { $lock } could not be taken: { $ext_err_txt }
```

Args: `ext_err_txt`, `lock`.

## local-instance-held

```fluent
the instance lock { $lock } is held by another process: another instance serves, or is starting, or is stopping
```

Args: `lock`.

## local-instance-publish

```fluent
could not publish the record at { $path }: { $ext_err_txt }
```

Args: `ext_err_txt`, `path`.

## local-instance-record-dir-mode

```fluent
the directory { $path } has mode { $mode }, wider than 700: another user may have replaced the record in it, so it is not read; run chmod 700 on it
```

Args: `mode`, `path`.

## local-instance-record-file-mode

```fluent
the record file { $path } has mode { $mode }, wider than 600: another user may have written it, so it is not read; remove it or run chmod 600 on it
```

Args: `mode`, `path`.

## local-instance-relative-dir

```fluent
{ $dir } is a relative path; the instance's directory is always an absolute one
```

Args: `dir`.

## local-instance-same-name

```fluent
the lock and the record are both named { $name }: they are two files
```

Args: `name`.
