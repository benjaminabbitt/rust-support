# local-serve diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## local-serve-bind

```fluent
could not serve at { $addr }: { $ext_err_txt }
```

Args: `addr`, `ext_err_txt`.

## local-serve-not-loopback

```fluent
{ $addr } is not a loopback address: the local transport serves on loopback alone
```

Args: `addr`.

## local-serve-stop

```fluent
the server at { $addr } did not stop cleanly: { $ext_err_txt }
```

Args: `addr`, `ext_err_txt`.

## local-serve-tls

```fluent
the server's identity cannot be used: its certificate or its private key was not accepted
```

Args: none.
