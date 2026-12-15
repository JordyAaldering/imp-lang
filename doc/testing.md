
- The unit tests should really only test internal implementation details of imp. They should not try to parse and test actual code examples. Those should be tested with integration tests instead.
- We could add behaviour-driven tests with `cucumber`. These would be useful for smaller code examples, which currently live in the unit tests.
- The examples/ folder should contain only 'real' examples. They show practical uses of imp, and serve as system tests.
