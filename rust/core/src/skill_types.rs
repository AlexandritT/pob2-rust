// CalcTools.doesTypeExpressionMatch uses postfix AND, OR and NOT.
// The operands left on the stack are alternatives.
pub(crate) fn matches(expression: &[u32], operators: [u32; 3], has: impl Fn(u32) -> bool) -> bool {
    let [and, or, not] = operators;
    let mut stack = Vec::<bool>::new();
    for &key in expression {
        if key == and || key == or {
            let right = stack.pop().expect("right skill type");
            let left = stack.pop().expect("left skill type");
            stack.push(if key == and {
                left && right
            } else {
                left || right
            });
        } else if key == not {
            let top = stack.last_mut().expect("negated skill type");
            *top = !*top;
        } else {
            stack.push(has(key));
        }
    }
    stack.into_iter().any(|n| n)
}
