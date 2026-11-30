use super::{dap, dap_source};
use me_script::{DebugResponse, DebugVariable};
use std::path::Path;

pub(super) fn response(root: &Path, response: DebugResponse) -> dap::Response {
    match response {
        DebugResponse::Ack => dap::Response::Ack,
        DebugResponse::StackTrace { frames, total } => dap::Response::StackTrace {
            frames: frames.into_iter().map(|frame| dap::StackFrame {
                id: frame.id as u32, name: frame.name, source: Some(dap_source(root, &frame.location.script_path)),
                line: frame.location.line, column: frame.location.col,
            }).collect(),
            total_frames: Some(total as u32),
        },
        DebugResponse::Scopes(scopes) => dap::Response::Scopes(scopes.into_iter().map(|scope| dap::Scope {
            name: scope.name.into(), variables_reference: scope.variables_reference as u32, expensive: false,
        }).collect()),
        DebugResponse::Variables(variables) => dap::Response::Variables(variables.into_iter().map(variable).collect()),
        DebugResponse::Evaluated(evaluated) => {
            let value = variable(evaluated);
            dap::Response::Evaluate(dap::Evaluation {
                result: value.value, type_name: value.type_name, variables_reference: value.variables_reference,
                named_variables: value.named_variables, indexed_variables: value.indexed_variables,
            })
        }
        DebugResponse::Breakpoints(_) => unreachable!("breakpoint response requires source and client IDs"),
    }
}

fn variable(value: DebugVariable) -> dap::Variable {
    dap::Variable {
        name: value.name, value: value.value, type_name: Some(value.type_name.into()),
        variables_reference: value.variables_reference.unwrap_or(0) as u32,
        indexed_variables: value.indexed_variables.map(|count| count as u32),
        ..Default::default()
    }
}
