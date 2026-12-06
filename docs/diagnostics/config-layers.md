# config-layers diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## config-layers-bad-at

```fluent
the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
```

Args: `at`, `overlay`, `segment`.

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

## config-layers-unregistered-overlay

```fluent
the stack of the overlay { $overlay } names #{ $named }, which no overlay registered { $named } is
```

Args: `named`, `overlay`.
