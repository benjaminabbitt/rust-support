# ply diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## ply-bad-at

```fluent
the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
```

Args: `at`, `overlay`, `segment`.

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

## ply-duplicate-overlay

```fluent
the overlay { $overlay } is registered twice
```

Args: `overlay`.

## ply-empty-virtual

```fluent
the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
```

Args: `at`, `path`.

## ply-overlay-registered-later

```fluent
the stack of the overlay { $overlay } names #{ $named }, registered after it (or it): a stack reads only the overlays registered before it
```

Args: `named`, `overlay`.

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
