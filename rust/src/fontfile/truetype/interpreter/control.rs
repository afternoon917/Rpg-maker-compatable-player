//! Instructions that change where the program goes on

use super::{Broken, Call, Callee, Definition, Interpreter, Owner};

const ELSE: u8 = 0x1b;
const FDEF: u8 = 0x2c;
const ENDF: u8 = 0x2d;
const NPUSHB: u8 = 0x40;
const NPUSHW: u8 = 0x41;
const IF: u8 = 0x58;
const EIF: u8 = 0x59;
const IDEF: u8 = 0x89;

impl Interpreter<'_> {
    /// `SkipCode`: goes to the next instruction without the numbers in the code.
    fn skip(&mut self) -> Result<u8, Broken> {
        self.work.take(1)?;
        self.position += self.length;
        let code = *self.code.get(self.position).ok_or(Broken)?;
        self.length = match code {
            NPUSHB | NPUSHW => {
                let count = self.code.get(self.position + 1).ok_or(Broken)?;
                2 + usize::from(*count) * usize::from(code - NPUSHB + 1)
            }
            0xb0..=0xb7 => usize::from(code - 0xb0) + 2,
            0xb8..=0xbf => usize::from(code - 0xb8) * 2 + 3,
            _ => 1,
        };
        Ok(code)
    }

    /// `Ins_IF`
    pub(super) fn skip_unless(&mut self) -> Result<(), Broken> {
        if self.argument(0) != 0 {
            return Ok(());
        }
        let mut depth = 1;
        loop {
            match self.skip()? {
                IF => depth += 1,
                ELSE if depth == 1 => return Ok(()),
                EIF => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return Ok(());
            }
        }
    }

    /// `Ins_ELSE`
    pub(super) fn skip_else(&mut self) -> Result<(), Broken> {
        let mut depth = 1;
        while depth != 0 {
            match self.skip()? {
                IF => depth += 1,
                EIF => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    /// `Ins_JMPR`, also for `JROT` and `JROF`
    pub(super) fn jump(&mut self) -> Result<(), Broken> {
        let distance = self.argument(0);
        if distance == 0 && self.arguments == 0 {
            return Err(Broken);
        }
        let target = (self.position as i64).wrapping_add(distance);
        self.position = usize::try_from(target).map_err(|_| Broken)?;
        if let Some(call) = self.calls.last()
            && self.position > self.definition(call.callee)?.end
        {
            return Err(Broken);
        }
        self.length = 0;
        if distance < 0 {
            self.jumps_left -= 1;
            if self.jumps_left < 0 {
                return Err(Broken);
            }
        }
        Ok(())
    }

    fn definition(&self, callee: Callee) -> Result<Definition, Broken> {
        let definition = match callee {
            Callee::Function(index) => self.functions.get(index),
            Callee::Instruction(index) => self.instructions.get(index),
        };
        definition.copied().ok_or(Broken)
    }

    /// `Ins_Goto_CodeRange`
    fn go_to(&mut self, owner: Owner, position: usize) -> Result<(), Broken> {
        self.code = self.task.programs.of(owner);
        self.code_owner = owner;
        self.position = position;
        self.length = 0;
        if self.code.is_empty() || position > self.code.len() {
            return Err(Broken);
        }
        Ok(())
    }

    fn enter(&mut self, callee: Callee, times: i64) -> Result<(), Broken> {
        let definition = self.definition(callee)?;
        self.calls.push(Call {
            caller: self.code_owner,
            back: self.position + 1,
            times,
            callee,
        });
        self.go_to(definition.owner, definition.start)
    }

    /// `Ins_CALL`, `Ins_LOOPCALL`
    pub(super) fn call(&mut self, number: i64, times: i64) -> Result<(), Broken> {
        let number = u32::try_from(number).map_err(|_| Broken)?;
        let index = self.find_function(number)?.ok_or(Broken)?;
        let is_active = self
            .functions
            .get(index)
            .is_some_and(|function| function.is_active);
        if !is_active {
            return Err(Broken);
        }
        self.check_calls()?;
        if times <= 0 {
            return Ok(());
        }
        self.enter(Callee::Function(index), times)
    }

    /// The first function with this number. Most fonts define them in order.
    fn find_function(&mut self, number: u32) -> Result<Option<usize>, Broken> {
        let index = number as usize;
        if self
            .functions
            .get(index)
            .is_some_and(|function| function.number == number)
        {
            return Ok(Some(index));
        }
        self.work.take(self.functions.len() / 16)?;
        let mut functions = self.functions.iter();
        Ok(functions.position(|function| function.number == number))
    }

    /// `Ins_ENDF`
    pub(super) fn end_function(&mut self) -> Result<(), Broken> {
        let call = self.calls.last_mut().ok_or(Broken)?;
        call.times -= 1;
        let call = *call;
        if call.times > 0 {
            self.position = self.definition(call.callee)?.start;
            self.length = 0;
            return Ok(());
        }
        self.calls.pop();
        self.go_to(call.caller, call.back)
    }

    /// `Ins_FDEF`
    pub(super) fn define_function(&mut self) -> Result<(), Broken> {
        if self.task.owner == Owner::Glyph {
            return Err(Broken);
        }
        let number = self.argument(0);
        let known = match u32::try_from(number) {
            Ok(number) => self.find_function(number)?,
            Err(_) => None,
        };
        let max = self.max_functions;
        let index = define(self.functions, known, max)?;
        let number = u16::try_from(number).map_err(|_| Broken)?;
        self.fill_definition(Callee::Function(index), number.into())
    }

    /// `Ins_IDEF`
    pub(super) fn define_instruction(&mut self) -> Result<(), Broken> {
        if self.task.owner == Owner::Glyph {
            return Err(Broken);
        }
        let number = self.argument(0);
        let mut instructions = self.instructions.iter();
        let known = instructions.position(|known| i64::from(known.number) == number);
        let index = define(self.instructions, known, self.max_instructions)?;
        let number = u8::try_from(number).map_err(|_| Broken)?;
        self.fill_definition(Callee::Instruction(index), number.into())
    }

    /// Writes down where the function is and goes to its end.
    fn fill_definition(&mut self, callee: Callee, number: u32) -> Result<(), Broken> {
        let (owner, start) = (self.code_owner, self.position + 1);
        self.change_definition(callee, |definition| {
            definition.number = number;
            definition.owner = owner;
            definition.start = start;
            definition.is_active = true;
        });
        loop {
            match self.skip()? {
                IDEF | FDEF => return Err(Broken),
                ENDF => break,
                _ => {}
            }
        }
        let end = self.position;
        self.change_definition(callee, |definition| definition.end = end);
        Ok(())
    }

    fn change_definition(&mut self, callee: Callee, change: impl Fn(&mut Definition)) {
        let definition = match callee {
            Callee::Function(index) => self.functions.get_mut(index),
            Callee::Instruction(index) => self.instructions.get_mut(index),
        };
        if let Some(definition) = definition {
            change(definition);
        }
    }

    /// `Ins_UNKNOWN`: the font can define the instructions that do not exist.
    pub(super) fn call_instruction(&mut self, code: u8) -> Result<(), Broken> {
        let mut instructions = self.instructions.iter();
        let index = instructions
            .position(|known| known.number == u32::from(code) && known.is_active)
            .ok_or(Broken)?;
        self.check_calls()?;
        self.enter(Callee::Instruction(index), 1)
    }

    /// The rest of `Ins_LOOPCALL`: too many calls are a mistake.
    pub(super) fn count_repeats(&mut self, times: i64) -> Result<(), Broken> {
        self.repeats_left -= times.max(0).min(self.repeats_left + 1);
        if self.repeats_left < 0 {
            return Err(Broken);
        }
        Ok(())
    }
}

/// The place of a definition: a known one, or a new one without a number yet. It stays there
/// even if the number is a mistake.
fn define(
    definitions: &mut Vec<Definition>,
    known: Option<usize>,
    max: usize,
) -> Result<usize, Broken> {
    if let Some(index) = known {
        return Ok(index);
    }
    if definitions.len() >= max {
        return Err(Broken);
    }
    definitions.push(Definition {
        number: 0,
        owner: Owner::Font,
        start: 0,
        end: 0,
        is_active: false,
    });
    Ok(definitions.len() - 1)
}
