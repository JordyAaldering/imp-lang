To overload expressions, like `+`, `-`, or selection, you can create an overload for the functions `add`, `sub`, or `sel`, respectively.
When such an expression is encountered by the parser, it will automatically rename the call to the corresponding function name. For example, `a + b` will be renamed to `add(a, b)`.
