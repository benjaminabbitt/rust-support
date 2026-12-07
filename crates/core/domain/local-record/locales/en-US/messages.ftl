endpoint-malformed = { $endpoint } is not an endpoint URL: it is https, a host and a port, and nothing else
endpoint-scheme = the endpoint scheme { $scheme } is not https
endpoint-plaintext = { $endpoint } is a plaintext endpoint: the local transport is TLS only
endpoint-port-zero = { $endpoint } names port 0, which asks to bind and is never a place to dial
cert-malformed = a certificate is DER, which starts with a SEQUENCE; this value is { $length } bytes long and is not one
