#!/usr/bin/env python3
# Copyright (c) 2026 Unfolded Circle ApS and/or its affiliates. <hello@unfoldedcircle.com>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Converts the AsyncAPI specification of the Integration API to JSON for the contract test.

The contract test (crates/ucr-integration/tests/contract.rs) checks the messages of a driver
against the schemas of the specification. The specification is YAML in the core-api repository
and is not copied into this one, so the test reads a JSON conversion that this script writes:

  tools/integration-api-schema.py <UCR-integration-asyncapi.yaml> <output.json>

Then run the test with the environment variable UC_INTEGRATION_API_SCHEMA set to the absolute
path of the output. CI does the same with the tag integration-api/v<version> of core-api, the
version being INTEGRATION_API_VERSION of the library.

Needs PyYAML.
"""

import json
import sys

import yaml


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as source:
        specification = yaml.safe_load(source)
    if "components" not in specification or "asyncapi" not in specification:
        print(f"{sys.argv[1]} is not an AsyncAPI specification", file=sys.stderr)
        return 1
    with open(sys.argv[2], "w", encoding="utf-8") as output:
        # Dates in the YAML, if any, are written as text.
        json.dump(specification, output, default=str)
    return 0


if __name__ == "__main__":
    sys.exit(main())
