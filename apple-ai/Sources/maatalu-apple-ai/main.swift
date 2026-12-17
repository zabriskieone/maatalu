// maatalu-apple-ai: Maatalu's bridge to Apple's on-device model.
//
//   maatalu-apple-ai --check          -> {"available": true} or {"available": false, "reason": "..."}
//   maatalu-apple-ai < request.json   -> {"text": "..."} or {"error": "..."}
//   maatalu-apple-ai --embed < texts.json -> {"language": "en", "revision": 1, "vectors": [[...], ...]}
//
// texts.json: {"sample": "text to judge the language by", "texts": ["...", ...]}. --embed uses the
// NaturalLanguage framework's sentence embeddings, which ship with macOS and need no Apple Intelligence.
// A text it can't embed gets an empty vector; a language with no sentence model gets {"error": ...}.
//
// request.json: {"instructions": "...", "prompt": "...", "maxTokens": 900, "schema": {JSON schema} | null}
// With a schema, Apple's guided generation shapes the answer, so it is always valid JSON of that shape.
// Nothing leaves the Mac: the model runs on device.
import Foundation
import FoundationModels
import NaturalLanguage

func emit(_ object: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: object) {
        FileHandle.standardOutput.write(data)
    }
}

/// A JSON-schema subset (object, array, string with optional enum, integer, number, boolean) as a dynamic schema.
func dynamicSchema(_ node: [String: Any], name: String) -> DynamicGenerationSchema {
    let type = node["type"] as? String ?? "string"
    switch type {
    case "object":
        let props = node["properties"] as? [String: Any] ?? [:]
        let requiredList = node["required"] as? [String] ?? []
        let required = Set(requiredList)
        let keys = requiredList.filter { props[$0] != nil } + props.keys.filter { !required.contains($0) }.sorted()
        let properties: [DynamicGenerationSchema.Property] = keys.compactMap { key in
            guard let child = props[key] as? [String: Any] else { return nil }
            return DynamicGenerationSchema.Property(
                name: key, description: nil, schema: dynamicSchema(child, name: "\(name)_\(key)"),
                isOptional: !required.contains(key))
        }
        return DynamicGenerationSchema(name: name, description: nil, properties: properties)
    case "array":
        let items = node["items"] as? [String: Any] ?? ["type": "string"]
        return DynamicGenerationSchema(arrayOf: dynamicSchema(items, name: "\(name)_item"),
                                       minimumElements: nil, maximumElements: nil)
    case "integer":
        return DynamicGenerationSchema(type: Int.self, guides: [])
    case "number":
        return DynamicGenerationSchema(type: Double.self, guides: [])
    case "boolean":
        return DynamicGenerationSchema(type: Bool.self, guides: [])
    default:
        if let choices = node["enum"] as? [String], !choices.isEmpty {
            let options: [String] = choices
            return DynamicGenerationSchema(name: name, description: nil, anyOf: options)
        }
        return DynamicGenerationSchema(type: String.self, guides: [])
    }
}

/// Errors worth reporting as they are, rather than retrying without the schema.
func isFinal(_ error: Error) -> Bool {
    // match error names only: every error's description includes the word "Context"
    let text = String(describing: error).lowercased()
    return ["exceededcontextwindow", "contextsizeexceeded", "guardrailviolation", "refusal", "ratelimited",
            "concurrentrequests", "assetsunavailable", "unsupportedlanguage"].contains { text.contains($0) }
}

if CommandLine.arguments.contains("--embed") {
    let input = FileHandle.standardInput.readDataToEndOfFile()
    guard let request = (try? JSONSerialization.jsonObject(with: input)) as? [String: Any],
          let texts = request["texts"] as? [String] else {
        emit(["error": "bad request"])
        exit(1)
    }
    let recognizer = NLLanguageRecognizer()
    recognizer.processString((request["sample"] as? String) ?? texts.prefix(40).joined(separator: "\n"))
    let language = recognizer.dominantLanguage ?? .english
    guard let embedding = NLEmbedding.sentenceEmbedding(for: language) else {
        emit(["error": "unsupported language", "language": language.rawValue])
        exit(0)
    }
    var vectors: [[Double]] = []
    vectors.reserveCapacity(texts.count)
    for text in texts {
        let v = embedding.vector(for: String(text.prefix(2000))) ?? []
        // Four decimal places is plenty for ranking and keeps the reply small.
        vectors.append(v.map { ($0 * 10000).rounded() / 10000 })
    }
    emit(["language": language.rawValue, "revision": embedding.revision, "vectors": vectors])
    exit(0)
}

let model = SystemLanguageModel.default

if CommandLine.arguments.contains("--check") {
    switch model.availability {
    case .available:
        emit(["available": true])
    case .unavailable(let reason):
        emit(["available": false, "reason": String(describing: reason)])
    @unknown default:
        emit(["available": false, "reason": "unknown"])
    }
    exit(0)
}

let input = FileHandle.standardInput.readDataToEndOfFile()
guard let request = (try? JSONSerialization.jsonObject(with: input)) as? [String: Any],
      let instructions = request["instructions"] as? String,
      let prompt = request["prompt"] as? String else {
    emit(["error": "bad request"])
    exit(1)
}
guard case .available = model.availability else {
    emit(["error": "unavailable"])
    exit(2)
}
let options = GenerationOptions(temperature: 0.2, maximumResponseTokens: request["maxTokens"] as? Int ?? 900)

if let schemaJSON = request["schema"] as? [String: Any] {
    do {
        let schema = try GenerationSchema(root: dynamicSchema(schemaJSON, name: "Summary"), dependencies: [])
        let session = LanguageModelSession(model: model, instructions: instructions)
        let response = try await session.respond(to: prompt, schema: schema, includeSchemaInPrompt: true, options: options)
        emit(["text": response.content.jsonString])
        exit(0)
    } catch {
        if isFinal(error) {
            emit(["error": String(describing: error)])
            exit(1)
        }
        // otherwise fall through and ask for plain JSON text, which Maatalu parses itself
    }
}

do {
    let session = LanguageModelSession(model: model, instructions: instructions)
    let response = try await session.respond(to: prompt, options: options)
    emit(["text": response.content])
} catch {
    emit(["error": String(describing: error)])
    exit(1)
}
