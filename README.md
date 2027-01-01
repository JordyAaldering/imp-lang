# IMP

[![Build](https://github.com/JordyAaldering/imp-lang/actions/workflows/build.yml/badge.svg)](https://github.com/JordyAaldering/imp-lang/actions/workflows/build.yml)
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)

IMP is a small, purely functional array language designed to be embedded in Rust applications.
It provides a focused language for array computations while leaving application logic, state, IO, and other side effects to Rust; the host language.

## Motivation

Why create yet another functional language?

One of the main benefits of functional programming is that evaluating an expression does not change anything outside it.
This makes programs easier to reason about and creates opportunities for optimisation.
Practical applications, however, rarely consist entirely of pure computations.
They need to interact with the outside world, maintain state, and perform side effects.

Functional languages have developed various approaches to accommodate these requirements, including monads, effect systems, and uniqueness types.
These approaches can be powerful, but they also add complexity to the language.

I believe that one of the main barriers to the wider adoption of functional languages is not the languages themselves, but their integration with existing software.
In practice, applications are rarely written from scratch.
They consist of existing code, often written in multiple languages, that has accumulated over years of development.
Replacing an entire application stack is usually too expensive and time-consuming to be realistic.

Replacing a smaller, performance-critical part is much more practical.
If a language provides substantial benefits for a particular task while integrating naturally with the surrounding application, adoption becomes considerably easier.

This is the approach I take with IMP.
Rather than make a functional language suitable for every aspect of application development, I want IMP to do one thing well and let an existing language handle the rest.
IMP handles array computations; Rust provides the surrounding application.

## Design

Integrating two languages is not without its challenges.
In particular, there are two key problems that IMP must address.

### Integration

The boundary between two languages should be as transparent as possible.
Values produced by IMP should be easy to consume in Rust, ideally as if Rust had produced them itself.
This requires careful handling of data representation and memory ownership.

IMP addresses this with generated Rust bindings and a supporting runtime library.
Arrays can cross the language boundary without requiring users to implement the interoperability manually.

### Specialisation

One of the key benefits of functional array languages is the ability to specialise functions for particular uses.
This allows the compiler to generate efficient implementations for particular combinations of argument types and shapes.
However, when an external host language calls those functions, the required specialisations may not be known at compile time.
Consequently, traditional compile-time specialisation is insufficient.

IMP addresses this by tracking function usage at runtime and generating specialised implementations on demand.
This allows the language to retain the benefits of specialisation even when its functions are called from an external application.

## Why keep the language small?

Integration and runtime specialisation both introduce implementation challenges.
Keeping the language itself small helps keep that complexity manageable.
IMP therefore does not provide general-purpose state management or side effects.
These remain the responsibility of the host language.

Keeping IMP purely functional reduces its feature set, simplifies its optimisations, and avoids many edge cases associated with mutable state.
It also gives users a smaller language to learn and reason about.
The goal is not to replace Rust, but to complement it: use Rust for the application and IMP for the array computations.

## Project structure

The workspace is organised around three core crates, with the remaining code providing examples and development support.

| Directory | Description |
|---|---|
| [`imp/`](imp/) | Rust runtime library. It defines the array types shared by IMP-generated code and the host application, plus the runtime functions called from generated code. |
| [`imp_lang/`](imp_lang/) | IMP compiler and command-line interface. It compiles IMP modules to native code and generates their Rust FFI wrappers. |
| [`stdlib/`](stdlib/) | IMP standard library. Its build script compiles the IMP functions during the Rust build. |
| [`examples/`](examples/) | Rust applications that use IMP for their computations. They also serve as system tests and demonstrations of host integration. |
| [`tools/`](tools/) | Development tools written in Rust. [`performance`](tools/performance/) compares the instruction counts of the benchmarks between two versions of the sources. |
| [`scripts/`](scripts/) | Helpers for building, testing, running individual compiler passes, inspecting documentation, and checking memory use. |
| [`docs/`](docs/) | The IMP book: language tutorial, formal rules, compiler development documentation, and feature design documents. |
