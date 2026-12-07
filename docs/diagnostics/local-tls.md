# local-tls diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## local-tls-generate

```fluent
the certificate could not be generated: { $ext_err_txt }
```

Args: `ext_err_txt`.

## local-tls-name

```fluent
{ $name } is not a name a certificate can carry: { $ext_err_txt }
```

Args: `ext_err_txt`, `name`.

## local-tls-window

```fluent
a certificate valid from { $now } seconds after the epoch for { $lifetime } seconds has a date no certificate can hold
```

Args: `lifetime`, `now`.
