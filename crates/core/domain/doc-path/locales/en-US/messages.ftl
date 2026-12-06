# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

empty-key = the path { $path } has an empty key at byte { $at }: an empty key is written ""
empty-virtual = the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
unclosed-quote = the path { $path } opens a quote at byte { $at } that never closes
bad-escape = the path { $path } has the escape \{ $found } at byte { $at }: only \" and \\ are escapes
bad-index = the path { $path } has the index [{ $found }] at byte { $at }: an index is decimal digits
unexpected = the path { $path } has { $found } at byte { $at }, where a . or a [ is wanted
