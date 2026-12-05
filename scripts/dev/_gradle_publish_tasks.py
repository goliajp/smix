"""Read the release's Maven publication tasks without running the release."""

import re
import sys

from _shell_lines import code_lines, release_text


def publish_tasks(entry):
    assignments = [
        match[1]
        for _, line in code_lines(release_text(entry))
        if (match := re.fullmatch(r'GRADLE_PUB_TASKS=\(([^)]*)\)\s*', line))
    ]
    if len(assignments) != 1:
        raise ValueError(f"expected one GRADLE_PUB_TASKS=(...) line in {entry}, found {len(assignments)}")
    return re.findall(r'"([^"]+)"', assignments[0])


if __name__ == "__main__":
    try:
        for task in publish_tasks(sys.argv[1]):
            print(task)
    except (OSError, ValueError) as error:
        sys.exit(str(error))
