# ply diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## ply-ambiguous-key

```fluent
the variable { $name } names a key that { $keys } all match, differing only in case: a variable's name loses its case, so it cannot tell which was meant
```

Args: `keys`, `name`.

## ply-bad-at

```fluent
the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
```

Args: `at`, `overlay`, `segment`.

## ply-bad-override-path

```fluent
the --config-set entry { $entry } has a path that is not one: { $cause }
```

Args: `cause`, `entry`.

## ply-bad-path

```fluent
the path { $path } is not one at byte { $at }: { $cause }
```

Args: `at`, `cause`, `path`.

## ply-decode-failed

```fluent
{ $path }: { $reason } (layer { $layer })
```

Args: `layer`, `path`, `reason`.

## ply-decode-failed-at-mapping

```fluent
{ $path }: { $reason }
```

Args: `path`, `reason`.

## ply-duplicate-layer

```fluent
the file { $path } is the layer { $layer }, which another layer is already: an origin would name two sources, so it is not added
```

Args: `layer`, `path`.

## ply-duplicate-overlay

```fluent
the overlay { $overlay } is registered twice
```

Args: `overlay`.

## ply-empty-key-segment

```fluent
the variable { $name } names an empty key: a name is keys joined by __, and none is empty
```

Args: `name`.

## ply-empty-override-path

```fluent
the --config-set entry { $entry } has an empty path before its =
```

Args: `entry`.

## ply-empty-virtual

```fluent
the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
```

Args: `at`, `path`.

## ply-layer-path-not-absolute

```fluent
the file { $path } of the layer { $layer } is not an absolute path: a layer is shown by the exact file, and a relative path names another by where it is read from
```

Args: `layer`, `path`.

## ply-not-a-key-path

```fluent
the --config-set entry { $entry } has { $segment } in its path: a flag sets a key of a mapping, and only keys are in its path
```

Args: `entry`, `segment`.

## ply-not-an-override

```fluent
the --config-set entry { $entry } is not <path>=<value>: it has no =
```

Args: `entry`.

## ply-not-utf8

```fluent
the variable { $name } holds a value that is not UTF-8
```

Args: `name`.

## ply-overlay-registered-later

```fluent
the stack of the overlay { $overlay } names #{ $named }, registered after it (or it): a stack reads only the overlays registered before it
```

Args: `named`, `overlay`.

## ply-required-layer-missing

```fluent
the file { $path } (layer { $layer }) must be there and is not
```

Args: `layer`, `path`.

## ply-sourced-needs-leaf

```fluent
{ $path } is a mapping, which is made of several layers and has no one to say: a Sourced is asked of a scalar or a whole list
```

Args: `path`.

## ply-unregistered-overlay

```fluent
the stack of the overlay { $overlay } names #{ $named }, which no overlay registered { $named } is
```

Args: `named`, `overlay`.
