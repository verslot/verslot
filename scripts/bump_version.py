"""Calculate stable versions and update only Verslot's Cargo version fields."""

import re
import tomllib
from dataclasses import dataclass

VERSION_PATTERN = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"


@dataclass(frozen=True, order=True)
class Version:
    major: int
    minor: int
    patch: int

    @classmethod
    def parse(cls, value: str) -> "Version":
        if not isinstance(value, str) or not re.fullmatch(VERSION_PATTERN, value):
            raise ValueError(f"Expected a stable version: {value}")
        return cls(*(int(part) for part in value.split(".")))

    def __str__(self) -> str:
        return f"{self.major}.{self.minor}.{self.patch}"


def bump_version(version: Version, level: str) -> Version:
    if level == "breaking" and version.major > 0:
        return Version(version.major + 1, 0, 0)
    if level in ("breaking", "minor"):
        return Version(version.major, version.minor + 1, 0)
    if level == "patch":
        return Version(version.major, version.minor, version.patch + 1)
    return version


def read_cargo_version(content: str) -> Version:
    packages = tomllib.loads(content).get("package", [])
    if isinstance(packages, dict):
        packages = [packages]
    packages = [package for package in packages if package.get("name") == "verslot"]
    if len(packages) != 1:
        raise ValueError("Expected exactly one Verslot package in each Cargo file")
    return Version.parse(packages[0].get("version", ""))


def replace_cargo_version(content: str, header: str, version: Version) -> str:
    sections = re.finditer(
        rf"^{re.escape(header)}[ \t]*(?:#[^\r\n]*)?\r?\n.*?(?=^\[|\Z)",
        content,
        re.MULTILINE | re.DOTALL,
    )
    for section in sections:
        package = tomllib.loads(section[0])["package"]
        if isinstance(package, list):
            package = package[0]
        if package.get("name") != "verslot":
            continue
        field = re.search(
            r"^[ \t]*version[ \t]*=[ \t]*(?P<quote>['\"])(?P<version>[^'\"\r\n]+)(?P=quote)",
            section[0],
            re.MULTILINE,
        )
        if field:
            start = section.start() + field.start("version")
            end = section.start() + field.end("version")
            return content[:start] + str(version) + content[end:]
    raise ValueError(f"Could not locate Verslot's version field under {header}")
