"""Lossless edits of the annotated subset of BepInEx config files."""
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
import codecs
import re

INTS = {'Byte': (0,255), 'SByte': (-128,127)}
for bits in (16,32,64):
    INTS['Int'+str(bits)] = (-(2**(bits-1)), 2**(bits-1)-1)
    INTS['UInt'+str(bits)] = (0,2**bits-1)
FLOATS = {'Single': Decimal('3.4028235e38'), 'Double': Decimal('1.7976931348623157e308'),
          'Decimal': Decimal('79228162514264337593543950335')}


@dataclass
class Field:
    index: int
    section: str
    key: str
    value: str
    kind: str
    description: str
    default: str | None
    choices: tuple
    flags: bool
    limits: tuple | None
    start: int

    @property
    def title(self):
        return re.sub(r'(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])',' ',self.key.replace('_',' '))

    def number(self, text):
        if self.kind in INTS:
            if not re.fullmatch(r'[+-]?[0-9]+',text):
                raise ValueError('Enter a whole number.')
            low,high=INTS[self.kind]
            if not low<=int(text)<=high:
                raise ValueError(f'Enter a value from {low} to {high}.')
        else:
            if not re.fullmatch(r'[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[Ee][+-]?[0-9]+)?',text):
                raise ValueError('Enter a number using a decimal point.')
        try:
            n=Decimal(text)
        except InvalidOperation:
            raise ValueError('Invalid number.')
        if self.kind in FLOATS and n.copy_abs()>FLOATS[self.kind]:
            raise ValueError('Number is too large.')
        return n

    def validate(self, value):
        if any(c in value for c in '\r\n\x00'):
            raise ValueError('Use a single line.')
        if value!=value.strip():
            raise ValueError('Remove spaces at the start or end.')
        if self.choices:
            selected=[v.strip() for v in value.split(',')] if self.flags else [value]
            if not all(v in self.choices for v in selected):
                raise ValueError('Choose a listed value.')
        elif self.kind=='Boolean':
            if value.lower() not in ('true','false'):
                raise ValueError('Expected true or false.')
        elif self.kind=='String':
            return
        elif self.kind not in INTS and self.kind not in FLOATS:
            raise ValueError('Unknown type.')
        if self.kind in INTS or self.kind in FLOATS:
            n=self.number(value)
            if self.limits:
                lo,hi=self.limits
                if not self.number(lo)<=n<=self.number(hi):
                    raise ValueError(f'Enter a value from {lo} to {hi}.')


def parse_field(index,section,line,comments):
    key,raw=line.split('=',1)
    key=key.strip()
    if not key or not section or '\x00' in line:
        raise ValueError('Invalid setting.')
    meta={}
    desc=[]
    flags=False
    for comment in comments:
        if comment.startswith('##'):
            desc.append(comment[2:].strip())
        elif comment.startswith('# Multiple values'):
            flags=True
        elif ':' in comment:
            name,detail=comment[1:].split(':',1)
            meta[name.strip()]=detail.strip()
    kind=meta.get('Setting type','')
    options=tuple(x.strip() for x in meta['Acceptable values'].split(',')) if 'Acceptable values' in meta else ()
    if not kind or (flags and not options) or '' in options:
        raise ValueError('Incomplete type information.')
    limits=None
    if 'Acceptable value range' in meta:
        parts=meta['Acceptable value range'].removeprefix('From ').split(' to ')
        if len(parts)!=2 or (kind not in INTS and kind not in FLOATS):
            raise ValueError('Unknown range.')
        limits=tuple(parts)
    field=Field(index,section,key,raw.strip(),kind,' '.join(desc).strip(),
                meta.get('Default value'),options,flags,limits,len(line)-len(raw.lstrip()))
    field.validate(field.value)
    if field.default is not None:
        try: field.validate(field.default)
        except ValueError: field.default=None
    return field


class Config:
    def __init__(self, raw, raw_only=False):
        self.bom=codecs.BOM_UTF8 if raw.startswith(codecs.BOM_UTF8) else b''
        self.text=raw.decode('utf-8-sig')
        self.lines=self.text.splitlines(keepends=True)
        self.fields=[]
        self.skipped=0
        if raw_only: return
        section=''
        comments=[]
        seen=set()
        for i,line in enumerate(self.lines):
            body=line.rstrip('\r\n')
            s=body.strip()
            if s.startswith('#'):
                comments.append(s)
                continue
            if s.startswith('[') and s.endswith(']'):
                section=s[1:-1].strip()
            elif '=' in body and not s.startswith(';'):
                identity=(section,body.split('=',1)[0].strip())
                if identity in seen:
                    self.fields=[]
                    self.skipped+=1
                    return
                seen.add(identity)
                try:
                    self.fields.append(parse_field(i,section,body,comments))
                except ValueError:
                    self.skipped+=1
            elif s and not s.startswith(';'):
                self.skipped+=1
            comments=[]

    def render(self, changes):
        lines=self.lines.copy()
        for field in self.fields:
            value=changes.get(field.index,field.value)
            if value==field.value: continue
            field.validate(value)
            line=lines[field.index]
            lines[field.index]=line[:field.start]+value+line[field.start+len(field.value):]
        return self.bom+''.join(lines).encode('utf8')

    def raw_edit(self,text):
        # Qt normalizes line breaks. Retain the original bytes for untouched text.
        if text==self.text.replace('\r\n','\n').replace('\r','\n'):
            return self.bom+self.text.encode('utf8')
        newline='\r\n' if '\r\n' in self.text else '\n'
        return self.bom+text.replace('\n',newline).encode('utf8')
