# local-record diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## local-record-cert-malformed

```fluent
a certificate is DER, which starts with a SEQUENCE; this value is { $length } bytes long and is not one
```

Args: `length`.

## local-record-endpoint-malformed

```fluent
{ $endpoint } is not an endpoint URL: it is https, a host and a port, and nothing else
```

Args: `endpoint`.

## local-record-endpoint-plaintext

```fluent
{ $endpoint } is a plaintext endpoint: the local transport is TLS only
```

Args: `endpoint`.

## local-record-endpoint-port-zero

```fluent
{ $endpoint } names port 0, which asks to bind and is never a place to dial
```

Args: `endpoint`.

## local-record-endpoint-scheme

```fluent
the endpoint scheme { $scheme } is not https
```

Args: `scheme`.
