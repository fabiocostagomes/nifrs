"""Confere respostas com a especificação e compara duas edições do contrato público."""
import json
import re
import subprocess
import sys
from pathlib import Path

SPEC = "crates/nifrs-cli/src/openapi.json"
CLI = "crates/nifrs-cli/src/cli.json"
JSON_TYPES = {dict: "object", list: "array", str: "string", bool: "boolean",
              int: "integer", float: "number", type(None): "null"}


def resolve(spec, schema):
    """Devolve os tipos admitidos e a definição, com referências e opcionais resolvidos."""
    if not isinstance(schema, dict):
        return set(), {}
    kinds = schema.get("type", [])
    kinds = {kinds} if isinstance(kinds, str) else set(kinds)
    body = dict(schema)
    options = schema.get("anyOf") or schema.get("oneOf") or []
    if "$ref" in schema:
        options = [spec["components"]["schemas"][schema["$ref"].rsplit("/", 1)[1]]]
    values = []
    for option in options:
        inner, detail = resolve(spec, option)
        kinds |= inner
        # As alternativas de uma enumeração juntam-se numa só lista de valores.
        values += [detail["const"]] if "const" in detail else detail.get("enum", [])
        body = {**{k: v for k, v in detail.items() if k not in ("anyOf", "oneOf", "$ref", "const", "enum")}, **body}
    if values:
        body.setdefault("enum", values)
    if not kinds and ("const" in body or "enum" in body):
        kinds = {JSON_TYPES[type(v)] for v in body.get("enum", [body.get("const")])}
    return kinds, body


def validate(spec, schema, value, path="$"):
    """Erros de tipo, campos em falta e campos que a especificação não descreve."""
    kinds, body = resolve(spec, schema)
    kind = JSON_TYPES[type(value)]
    if kinds and kind not in kinds and not (kind == "integer" and "number" in kinds):
        return [f"{path} é {kind} em vez de {'/'.join(sorted(kinds))}"]
    if value is None:
        return []
    errors = []
    if "const" in body and value != body["const"]:
        errors.append(f"{path} tem um valor inesperado ({value})")
    if "enum" in body and value not in body["enum"]:
        errors.append(f"{path} tem um valor por documentar ({value})")
    if kind == "object" and ("properties" in body or "additionalProperties" in body):
        fields, others = body.get("properties", {}), body.get("additionalProperties")
        errors += [f"{path}.{key} em falta" for key in body.get("required", []) if key not in value]
        for key, item in value.items():
            if key in fields:
                errors += validate(spec, fields[key], item, f"{path}.{key}")
            elif others is None:
                errors.append(f"{path}.{key} por documentar")
            else:
                errors += validate(spec, others, item, f"{path}.{key}")
    elif kind == "array" and "items" in body:
        for item in value:
            errors += validate(spec, body["items"], item, f"{path}[]")
    return sorted(set(errors))


def check(spec, names, value, label):
    """Aceita a resposta se um dos esquemas indicados a descrever por completo."""
    names = [names] if isinstance(names, str) else names
    results = [validate(spec, {"$ref": f"#/components/schemas/{name}"}, value) for name in names]
    if all(results):
        raise AssertionError(f"{label} diverge do contrato. " + "; ".join(min(results, key=len)[:8]))


def narrower(old, new, before, after, path, seen=()):
    """Mudanças numa resposta capazes de quebrar quem já a lê."""
    pair = json.dumps([before, after], sort_keys=True)
    if pair in seen:
        return []
    seen = (*seen, pair)
    a_kinds, a = resolve(old, before)
    b_kinds, b = resolve(new, after)
    accepted = a_kinds | ({"integer"} if "number" in a_kinds else set())
    if a_kinds and (not b_kinds or b_kinds - accepted):
        return [f"{path} passou de {'/'.join(sorted(a_kinds))} para {'/'.join(sorted(b_kinds)) or 'qualquer tipo'}"]
    errors = []
    fields = b.get("properties", {})
    for key, schema in a.get("properties", {}).items():
        if schema is not True and schema.get("deprecated") and key not in fields:
            continue
        if key not in fields:
            errors.append(f"{path}.{key} desapareceu")
        elif key in a.get("required", []) and key not in b.get("required", []):
            errors.append(f"{path}.{key} deixou de ser obrigatório")
        else:
            errors += narrower(old, new, schema, fields[key], f"{path}.{key}", seen)
    for key, suffix in (("items", "[]"), ("additionalProperties", ".*")):
        if isinstance(a.get(key), dict):
            errors += narrower(old, new, a[key], b.get(key, {}), path + suffix, seen)
    return errors


def parameters(spec, operation):
    items = [spec["components"]["parameters"][p["$ref"].rsplit("/", 1)[1]] if "$ref" in p else p
             for p in operation["parameters"]]
    return {(p["in"], p["name"]): p for p in items}


def narrows_enum(before, after):
    if "enum" not in after:
        return False
    if before.get("type") == "boolean":
        # Em JSON, os números 0 e 1 não substituem false e true.
        allowed = {v for v in after["enum"] if isinstance(v, bool)}
        return not allowed.issuperset(before.get("enum", [False, True]))
    return "enum" not in before or not set(before["enum"]).issubset(after["enum"])


def breaking(old, new):
    errors = []
    for path, item in old["paths"].items():
        if path not in new["paths"]:
            errors.append(f"{path} desapareceu")
            continue
        for method, before in item.items():
            after = new["paths"][path].get(method)
            if after is None:
                errors.append(f"{method.upper()} {path} desapareceu")
                continue
            a, b = parameters(old, before), parameters(new, after)
            errors += [f"{path} perdeu o parâmetro {name}" for _, name in a.keys() - b.keys()]
            errors += [f"{path} passou a exigir {key[1]}" for key, p in b.items()
                       if p.get("required") and not a.get(key, {}).get("required")]
            for key in a.keys() & b.keys():
                x, y = a[key]["schema"], b[key]["schema"]
                if x.get("type") != y.get("type") or narrows_enum(x, y):
                    errors.append(f"{path} restringiu o parâmetro {key[1]}")
            content = after["responses"]["200"]["content"]
            for kind, body in before["responses"]["200"]["content"].items():
                if kind not in content:
                    errors.append(f"{path} deixou de devolver {kind}")
                else:
                    errors += narrower(old, new, body["schema"], content[kind]["schema"], path)
    for group in ("x-cli", "x-mcp"):
        for name, schemas in old.get(group, {}).items():
            after = new[group].get(name)
            if after is None:
                errors.append(f"{group} perdeu {name}")
                continue
            lists = [[s] if isinstance(s, str) else s for s in (schemas, after)]
            if len(lists[1]) != len(lists[0]):
                errors.append(f"{group} mudou as respostas de {name}")
                continue
            for x, y in zip(*lists):
                errors += narrower(old, new, {"$ref": f"/{x}"}, {"$ref": f"/{y}"}, f"{group} {name}")
    return sorted(set(errors))


def argument(before, after, label):
    """Mudanças num argumento capazes de quebrar um comando já escrito."""
    errors = []
    unlimited = float("inf")
    if after["min"] > before["min"] or after.get("max", unlimited) < before.get("max", unlimited):
        errors.append(f"{label} mudou o número de valores")
    if after.get("required") and not before.get("required"):
        errors.append(f"{label} passou a ser obrigatório")
    if not before.get("required") and before.get("default", []) != after.get("default", []):
        errors.append(f"{label} mudou o valor por omissão")
    if before.get("delimiter") != after.get("delimiter"):
        errors.append(f"{label} mudou o separador")
    if "values" in after and ("values" not in before or set(before["values"]) - set(after["values"])):
        errors.append(f"{label} restringiu os valores")
    return errors


def names(option):
    return [f"--{n}" for n in option.get("long", [])] + [f"-{n}" for n in option.get("short", [])]


def breaking_cli(old, new, path="nifrs", old_globals=(), new_globals=()):
    """Comandos, argumentos e opções retirados ou restringidos. O que já estava oculto pode sair."""
    errors = []
    accepted = {name: option for option in (*new_globals, *new["options"]) for name in names(option)}
    known = {name for option in (*old_globals, *old["options"]) for name in names(option)}
    for option in old["options"]:
        if option.get("hidden"):
            continue
        for name in names(option):
            if name not in accepted:
                errors.append(f"{path} perdeu {name}")
                continue
            errors += argument(option, accepted[name], f"{path} {name}")
            if option.get("global") and not accepted[name].get("global"):
                errors.append(f"{path} {name} deixou de servir para todos os comandos")
    errors += [f"{path} passou a exigir {names(option)[0]}" for option in new["options"]
               if option.get("required") and known.isdisjoint(names(option))]
    for i, before in enumerate(old["positionals"]):
        label = f"{path}, argumento {i + 1},"
        if i < len(new["positionals"]):
            errors += argument(before, new["positionals"][i], label)
        elif not before.get("hidden"):
            errors.append(f"{label} desapareceu")
    errors += [f"{path} passou a exigir mais um argumento" for item in new["positionals"][len(old["positionals"]):]
               if item.get("required")]
    commands = {alias: item for name, item in new["commands"].items() for alias in (name, *item.get("aliases", []))}
    old_globals = (*old_globals, *(o for o in old["options"] if o.get("global")))
    new_globals = (*new_globals, *(o for o in new["options"] if o.get("global")))
    for name, before in old["commands"].items():
        for alias in (name, *before.get("aliases", [])):
            if alias in commands:
                errors += breaking_cli(before, commands[alias], f"{path} {alias}", old_globals, new_globals)
            elif not before.get("hidden"):
                errors.append(f"{path} {alias} desapareceu")
    return sorted(set(errors))


def main(reference=None):
    root = Path(__file__).parent.parent
    git = lambda *args: subprocess.check_output(["git", *args], cwd=root, text=True).strip()
    reference = reference or git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*")
    old = json.loads(git("show", f"{reference}:{SPEC}"))
    new = json.loads((root / SPEC).read_text())
    errors = breaking(old, new)
    # A v0.17.0 é anterior à descrição da CLI. Até à versão seguinte, serve a primeira edição guardada.
    first = git("log", "--diff-filter=A", "--format=%H", "--", CLI).splitlines()
    source = reference if git("ls-tree", "--name-only", reference, "--", CLI) else first[-1] if first else None
    if source:
        errors += breaking_cli(json.loads(git("show", f"{source}:{CLI}")), json.loads((root / CLI).read_text()))
    # Só uma nova versão principal pode retirar campos sem aviso prévio.
    major = re.search(r'(?m)^version = "(\d+)\.', (root / "Cargo.toml").read_text())[1]
    if errors and int(major) <= max(1, int(reference.lstrip("v").split(".")[0])):
        raise SystemExit(f"Contrato incompatível com {reference}\n" + "\n".join(errors))
    print(f"Contrato compatível com {reference}.")


if __name__ == "__main__":
    main(*sys.argv[1:])
