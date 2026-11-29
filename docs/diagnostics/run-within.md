# run-within diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## run-within-kill-failed

```fluent
{ $program } outlived its deadline or was to be stopped, and could not be killed: { $reason }
```

Args: `program`, `reason`.

## run-within-not-found

```fluent
{ $program } was not found, or the directory to run it in was not: { $reason }
```

Args: `program`, `reason`.

## run-within-unrunnable

```fluent
{ $program } could not be started: { $reason }
```

Args: `program`, `reason`.

## run-within-wait-failed

```fluent
{ $program } could not be waited on, and was killed: { $reason }
```

Args: `program`, `reason`.
