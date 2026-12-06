# config-layers diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## config-layers-bad-at

```fluent
the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
```

Args: `at`, `overlay`, `segment`.

## config-layers-bad-path

```fluent
the path { $path } is not one at byte { $at }: { $cause }
```

Args: `at`, `cause`, `path`.

## config-layers-decode-failed

```fluent
the node at { $path } does not decode as the type asked for: { $reason }
```

Args: `path`, `reason`.

## config-layers-duplicate-overlay

```fluent
the overlay { $overlay } is registered twice
```

Args: `overlay`.

## config-layers-empty-virtual

```fluent
the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
```

Args: `at`, `path`.

## config-layers-unregistered-overlay

```fluent
the stack of the overlay { $overlay } names #{ $named }, which no overlay registered { $named } is
```

Args: `named`, `overlay`.
