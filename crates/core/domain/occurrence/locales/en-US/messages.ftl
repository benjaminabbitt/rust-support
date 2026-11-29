# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

not-v7 = the id { $text } is not a version 7 UUID: it is version { $version }, variant { $variant }
bad-uuid = { $text } is not a UUID: it is written as 8-4-4-4-12 hexadecimal digits
field-out-of-range = the { $field } { $value } does not fit its { $bits } bits
traceparent-too-short = the traceparent is { $length } characters: the shortest is 55
traceparent-version = the traceparent version { $found } is not valid: ff is reserved
traceparent-field = the traceparent { $field } { $found } is malformed: { $why }
traceparent-zero = the traceparent { $field } is all zeros, which is not a valid id
