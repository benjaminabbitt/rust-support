# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

unregistered-overlay = the stack of the overlay { $overlay } names #{ $named }, which no overlay registered { $named } is
duplicate-overlay = the overlay { $overlay } is registered twice
bad-at = the overlay { $overlay } is placed at { $at }, which has { $segment }: only keys and the one-segment * are placed at
decode-failed = { $path }: { $reason } (layer { $layer })
decode-failed-at-mapping = { $path }: { $reason }
sourced-needs-leaf = { $path } is a mapping, which is made of several layers and has no one to say: a Sourced is asked of a scalar or a whole list
bad-path = the path { $path } is not one at byte { $at }: { $cause }
empty-virtual = the path { $path } has a # with no name after it at byte { $at }: a virtual segment is #name, and a key that starts with # is written quoted
overlay-registered-later = the stack of the overlay { $overlay } names #{ $named }, registered after it (or it): a stack reads only the overlays registered before it
not-an-override = the --config-set entry { $entry } is not <path>=<value>: it has no =
empty-override-path = the --config-set entry { $entry } has an empty path before its =
bad-override-path = the --config-set entry { $entry } has a path that is not one: { $cause }
not-a-key-path = the --config-set entry { $entry } has { $segment } in its path: a flag sets a key of a mapping, and only keys are in its path
empty-key-segment = the variable { $name } names an empty key: a name is keys joined by __, and none is empty
ambiguous-key = the variable { $name } names a key that { $keys } all match, differing only in case: a variable's name loses its case, so it cannot tell which was meant
not-utf8 = the variable { $name } holds a value that is not UTF-8
required-layer-missing = the file { $path } (layer { $layer }) must be there and is not
duplicate-layer = the file { $path } is the layer { $layer }, which another layer is already: an origin would name two sources, so it is not added
layer-path-not-absolute = the file { $path } of the layer { $layer } is not an absolute path: a layer is shown by the exact file, and a relative path names another by where it is read from
