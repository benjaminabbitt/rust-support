# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

parse = the { $format } text does not parse: { $ext_err_txt }
document = the { $format } document: { $cause }
not-round-trip = the object written as { $format } would not read back as it is
stamp-mismatch = the object written as { $format } would read as version { $found }, not the current { $current }: its type must carry its version
input = the input could not be read: { $ext_err_txt }
not-utf8 = the input is not UTF-8 text: { $ext_err_txt }
output = the output could not be written: { $ext_err_txt }
needs-file = the schema version is kept in { $key }, a file beside the document, and the document is a stream with no file
read = { $path } could not be read: { $ext_err_txt }
write = { $path } could not be written: { $ext_err_txt }
exists = { $path } is already there: a create never replaces a file
backup-exists = the backup { $path } is already there: it is never overwritten
backup = the backup { $path } could not be made: { $ext_err_txt }
changed-since-read = { $path } changed after it was read: nothing was written
migrate = { $path } does not migrate: { $cause }
key-not-scalar = an object's mapping key is a { $found }: a document's keys are text
duplicate-key = an object has the key { $key } twice in one mapping
encode = an object does not serialize: { $ext_err_txt }
no-such-path = the edit { $edit } names { $path }, which the document does not hold
path-taken = the edit { $edit } puts a key at { $path }, which the document already holds
unsupported = the { $format } form cannot { $edit } at { $path }
aliased-anchor = the { $format } node at { $path } is the anchor &{ $anchor }, which an alias repeats: an edit there would change every alias too, so it is refused
