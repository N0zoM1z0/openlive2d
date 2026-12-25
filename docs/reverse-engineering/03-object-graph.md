# Object graph documents

The root entry of a CAFF container (tag `main_xml`) is an XML document that
stores a graph of Java objects. Read from the reference's serializer and
checked by writing the documents of real files back byte for byte.

## Layout

```xml
<?xml version="1.0" encoding="UTF-8"?>
<?version ClassName:3?>          one per class with a version
<?import full.class.Name?>       one per class used
<root>
<shared> objects used more than once </shared>
<main> the stored object </main>
</root>
```

Elements are separated by a line feed without indentation. An element without
content is written as `<tag />`. The document ends with an empty line.

The imports are the classes that occur in the document (also as the type of an
array), sorted. The versions are in the order of a Java hash map. Both follow
from the contents, so `l2d_xml::Objects` writes a document from its object graph
alone; for all eight sample projects the result is equal byte for byte.

## Objects

- The tag is the simple class name.
- Fields are child elements with `xs.n` = field name. Simple values may be
  attributes of the object instead.
- Fields of a superclass are in a child with `xs.n="super"`, whose tag is the
  superclass.
- `<null xs.n="…" />` is a null field.
- An object that is met a second time moves to `<shared>`. It gets `xs.id`
  (`#0`, `#1`, … in the order in which second uses were found; the list has the
  same order) and `xs.idx` (its position in the order of first writing). Every
  use becomes an empty element with `xs.ref`.
- Objects are counted when their element begins, before their fields: objects of
  classes, lists, maps, sets and arrays. Not counted, and written again at every
  use, are numbers, booleans, strings, enum constants, files and null. The
  superclass part of an object is not an object.
- Cycles are normal: a child refers to its owner.

## Values

| Tag | Content |
| --- | --- |
| `s`, `i`, `f`, `b`, … | string, int, float, boolean as Java prints them |
| `int-array`, `float-array`, … | `count` attribute, values separated by spaces |
| `file` | `path` = name of another entry of the container |
| enum classes | `v` = constant name |
| `…Guid` | `uuid` and a `note` for people |
| `…Id` | `idstr` |

A string goes into an attribute only when it is shorter than 66 characters and
valid as character data; otherwise it becomes an `s` element.

Floats are written the way Java prints them (`0.75000006`, `1.0E-4`): the
shortest digits that read back to the same value, with an exponent outside
1e-3 to 1e7.

The reference brings Java 17, whose number printing has two habits that newer
versions and other languages do not share. Of two shortest texts that are equally
near it takes the one with an even last digit (`46829.562`, not `46829.563`). Whole
numbers from 1e7 on that need more bits than the type has show all digits that say
something, also those that are not needed (`1.28347354E9`). Checked with 700,000
numbers printed by that Java: 31 differ, all beyond 1e24.
