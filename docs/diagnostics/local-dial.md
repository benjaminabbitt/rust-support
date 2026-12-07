# local-dial diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## local-dial-connect

```fluent
could not connect to { $endpoint } with the pinned certificate: { $ext_err_txt }
```

Args: `endpoint`, `ext_err_txt`.

## local-dial-endpoint

```fluent
the endpoint cannot be dialed: { $cause }
```

Args: `cause`.

## local-dial-tls

```fluent
the pinned certificate cannot be used as a trust root: { $ext_err_txt }
```

Args: `ext_err_txt`.
