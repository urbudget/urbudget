        if let phase = ProcessInfo.processInfo.environment["BANK_PHASE"] {
            let url = URL.documentsDirectory.appendingPathComponent("v2-" + phase + ".json")
            do {
                var request: JSON = ["phase": .string(phase)]
                if phase == "import" {
                    let budget = try NativeCore.service("saved_budget")["budget"]
                    let review = try NativeCore.service("simplefin_sync")["reviews"][0]
                    let rows = try BankReview.prepare(rows: review.rows("rows"), budget: budget,
                                                      allowIdlessDuplicate: false, candidateSets: review["candidateSets"].array)
                    guard rows.count == 4, review.text("accountId") == "cash", rows[0].source["filing"]["group"].isNull else {
                        throw AppError("Unexpected fixture rows")
                    }
                    let selected = Dictionary(uniqueKeysWithValues: rows.indices.map { ($0,"new") })
                    request["nativeChoices"] = BankReview.choices(rows, selected, allowIdlessDuplicate: false, mode: "smart")
                }
                let result = try NativeCore.service("qa_bank", request)
                try result.data().write(to: url, options: .atomic)
            } catch {
                try? Data(error.localizedDescription.utf8).write(to: url, options: .atomic)
                throw error
            }
        }
