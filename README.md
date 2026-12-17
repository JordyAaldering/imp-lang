# imp

**imp** is a functional array programming language designed to integrate directly into existing Rust programs.
It provides a small, purely functional language for expressing array computations, while leaving application logic, state, and side effects to the host language.

## Motivation

Why create yet another functional language?

One of the main benefits of functional programming is referential transparency.
It makes programs easier to reason about and provides opportunities for optimisation.
However, practical applications rarely consist entirely of pure computations.
They need to interact with the outside world, maintain state, and perform side effects.

Functional languages have developed various approaches to accommodate these requirements, including monads, effect systems, and uniqueness types.
These approaches can be powerful, but they also introduce complexity into the language.

I believe, however, that one of the main barriers to the widespread adoption of functional languages is not necessarily the languages themselves, but their integration with existing software.
In practice, applications are rarely written from scratch.
They consist of existing code, often written in multiple languages, that has accumulated over years of development.
Replacing an entire application stack with a different language is simply too expensive and time-consuming to be a realistic option for most organisations.

Replacing a smaller, performance-critical part of an application is a much more realistic proposition.
If a language can provide substantial benefits for a particular task while integrating seamlessly with the surrounding application, adopting it becomes considerably easier.

This is the approach I take with imp.
Rather than trying to make a functional language suitable for every aspect of application development, I believe it is better to make it good at one thing and let an existing language handle the rest.
For imp, that one thing is array programming.
Rust provides the surrounding application, while imp handles the functional computations.

## Design

Integrating two languages is not without its challenges.
In particular, there are two key problems that imp must address.

### Integration

The boundary between two languages should be as transparent as possible.
Values produced by imp should be easy to use in the host language, ideally as if they had been produced by Rust itself.
This requires careful handling of data representation and memory ownership.

imp addresses this through generated Rust bindings and a supporting runtime library, allowing arrays to cross the language boundary without requiring users to manually implement the necessary interoperability.

### Specialisation

One of the key benefits of functional array languages is the ability to specialise functions based on how they are used.
This allows the compiler to generate efficient implementations for particular combinations of argument types and shapes.
However, when functions are primarily called from an external host language, their usage cannot necessarily be determined at compile time.
Consequently, traditional compile-time specialisation is insufficient.

imp addresses this by tracking function usage at runtime and generating specialised implementations on demand.
This allows the language to retain the benefits of specialisation even when its functions are called from an external application.

## Why keep the language small?

Both integration and runtime specialisation introduce implementation challenges.
However, I believe the overall complexity can be kept manageable by limiting the scope of the language itself.
In particular, imp does not aim to provide general-purpose state management or side effects.
These remain the responsibility of the host language.

Keeping imp purely functional reduces the size of its feature set, simplifies its optimisations, and avoids many of the edge cases that arise when dealing with mutable state.
It also gives users a smaller language to learn and reason about.
The goal is not to replace Rust, but to complement it: use Rust for the application and imp for the array computations.

# Project structure

| Directory | Description |
|-----------|-------------|
| `imp_lang` | The _imp_ compiler. |
| `imp_core` | The _imp_ runtime library, used by both the generated code and by the host application to provide the imp data structures. |
| `stdlib` | The _imp_ standard library, providing common functions and types. |
| `examples` | Example programs demonstrating the use of imp, also used as system tests. |
